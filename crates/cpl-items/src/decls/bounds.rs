//! A parameter's bounds as checking sees them: a bound through a trait alias is its
//! supertraits and its `where`s (R08.2.6), so checking never sees the alias.

use super::build::SigCx;
use super::*;
use cpl_syntax::ast::{AstNode, GenericArg, Type};
use std::collections::BTreeMap;

/// Bound `tr` of `param`, written with `k` arguments, as the heads [`hidden_params`] reads: an
/// alias's are its supertraits', so `G: WeightedNext<V, W>` names `G.Arc` as `G: Next<V>` does.
pub(super) fn push_heads(
    cx: SigCx,
    heads: &mut Vec<(Sym, usize, TraitId, usize)>,
    param: Sym,
    tr: TraitId,
    k: usize,
) {
    let t = cx.items.t(tr);
    if t.alias {
        for s in &t.supers {
            push_heads(cx, heads, param, s.tr, s.args.len());
        }
        return;
    }
    let j = heads.iter().filter(|h| h.0 == param).count();
    heads.push((param, j, tr, k));
}

/// Bounds as `(parameter, trait)` pairs.
pub(super) type Bounds = Vec<(usize, TraitRef)>;

/// Bound `r` of parameter `i`, the `key`th of its bound: its left-out arguments the parameters
/// [`hidden_params`] gave them, then its defaults, pushed to `out`; what its trait says of its
/// associated types, which holds of the parameters naming them, goes to `implied`. An alias is pushed as its
/// supertraits and its `where`s (R08.2.6), so checking never sees it. Gives how many of the
/// parameter's heads it took.
pub(super) fn bound_ref(
    cx: SigCx,
    mut r: TraitRef,
    i: usize,
    key: (Sym, usize),
    hidden: &Hidden,
    (out, implied): (&mut Bounds, &mut Bounds),
) -> usize {
    if cx.items.t(r.tr).alias {
        // An alias is its supertraits, then each `where` as a bound on the associated type it
        // names.
        let r = super::members::with_defaults(cx.items, r, &Ty::Param(i));
        let t = cx.items.t(r.tr);
        let mut tys = vec![Ty::Param(i)];
        tys.extend(r.args.iter().cloned());
        let sub = Subst {
            tys: &tys,
            sets: &[],
        };
        let start = out.len();
        let mut took = 0;
        for s in &t.supers {
            let s = TraitRef {
                tr: s.tr,
                args: s.args.iter().map(|a| sub.ty(a)).collect(),
            };
            took += bound_ref(
                cx,
                s,
                i,
                (key.0, key.1 + took),
                hidden,
                (&mut *out, &mut *implied),
            );
        }
        for (a, w) in &t.wheres {
            let arc = (out[start..].iter().filter(|(p, _)| *p == i)).find_map(|(_, s)| {
                let st = cx.items.t(s.tr);
                let a = cx.syms.text(*a);
                let k = st.assoc.iter().position(|n| n == a)?;
                s.args.get(st.defaults.len() - st.assoc.len() + k).cloned()
            });
            if let Some(Ty::Param(ai)) = arc {
                let w = TraitRef {
                    tr: w.tr,
                    args: w.args.iter().map(|x| sub.ty(x)).collect(),
                };
                // `G.Arc` is no head of its own, so its bound leaves nothing out.
                bound_ref(
                    cx,
                    w,
                    ai,
                    (key.0, usize::MAX),
                    hidden,
                    (&mut *out, &mut *implied),
                );
            }
        }
        return took;
    }
    if let Some((_, ks)) = hidden
        .iter()
        .find(|(h, _)| *h == HiddenOf::Head(key.0, key.1))
    {
        r.args.extend(ks.clone().map(Ty::Param));
    }
    let r = super::members::with_defaults(cx.items, r, &Ty::Param(i));
    let mut tys = vec![Ty::Param(i)];
    tys.extend(r.args.iter().cloned());
    let sub = Subst {
        tys: &tys,
        sets: &[],
    };
    for (a, ab) in &cx.items.t(r.tr).assoc_bounds {
        if let Ty::Param(ai) = tys[*a] {
            let mut ab = TraitRef {
                tr: ab.tr,
                args: ab.args.iter().map(|t| sub.ty(t)).collect(),
            };
            // Its trait's associated types are the hidden parameters standing for them, never
            // their defaults: `S.Out: Seq<T>` has whatever `Taken` `S.Out`'s impl chose.
            let of = HiddenOf::Assoc(ai, ab.tr);
            if let Some((_, ks)) = hidden.iter().find(|(h, _)| *h == of) {
                ab.args.extend(ks.clone().map(Ty::Param));
            }
            if ab.args.len() == cx.items.t(ab.tr).defaults.len() {
                implied.push((ai, ab));
            }
        }
    }
    let supers = super::hidden::open_bounds(cx, hidden, key, &r, i);
    out.push((i, r));
    implied.extend(supers.into_iter().map(|s| (i, s)));
    1
}

/// A rest parameter's trait: its name and form, and the trait with its index.
pub(super) type RestTrait = ((Sym, crate::records::Form), (TraitId, usize));

/// Each `without` the signature takes of a row-bound parameter bounds it by that form's trait,
/// once per trait.
pub(super) fn row_bounds(
    d: &Decls,
    rows: Vec<tyconv::Row>,
    rest_traits: &[RestTrait],
    generics: &[Sym],
    hidden: &Hidden,
    (out, implied): (&mut Bounds, &mut Bounds),
) {
    let mut seen = Vec::new();
    for (i, form, args) in rows {
        let row = |((r, g), _): &&((Sym, _), _)| generics.get(i) == Some(r) && *g == form;
        let Some(((r, _), (tr, j))) = rest_traits.iter().find(row) else {
            continue;
        };
        let key = (*r, *j);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        bound_ref(
            d.cx(),
            TraitRef { tr: *tr, args },
            i,
            key,
            hidden,
            (out, implied),
        );
    }
}

/// `f`'s stated bounds, spread by [`bound_ref`] over its own and implied ones, and its
/// field-wise ones `fields(T): Tr` (R08.2.13).
pub(super) fn stated(
    cx: &mut TyCx,
    d: &Decls,
    f: &forms::FnForm,
    generics: &[Sym],
    hidden: &Hidden,
    errors: &mut Vec<Msg>,
) -> (Bounds, Bounds, Vec<FieldBound>) {
    let (mut bounds, mut implied) = (Vec::new(), Vec::new());
    let mut nth_bound: Vec<(Sym, usize)> = Vec::new();
    for b in &f.bounds {
        let k = (nth_bound.iter().position(|(s, _)| *s == b.param)).unwrap_or_else(|| {
            nth_bound.push((b.param, 0));
            nth_bound.len() - 1
        });
        let j = &mut nth_bound[k].1;
        let Some(i) = generics.iter().position(|g| *g == b.param) else {
            unparam(cx, b, errors);
            *j += 1;
            continue;
        };
        *j += match trait_ref(cx, &b.tr, errors) {
            Some(r) => bound_ref(
                d.cx(),
                r,
                i,
                (b.param, *j),
                hidden,
                (&mut bounds, &mut implied),
            ),
            None => 1,
        };
    }
    let fields = field_bounds(cx, &f.field_bounds, generics, f.span, errors);
    (bounds, implied, fields)
}

/// A `where` bound on no parameter of its fn or impl: what it is on is read as a type, so a
/// name that is none is E0204 where it is written (R08.2.1). `G.Arc` is a parameter's
/// associated type, which its own bounds answer.
fn unparam(cx: &mut TyCx, b: &forms::BoundForm, errors: &mut Vec<Msg>) {
    if let Some(on @ Type::Path(p)) = &b.on {
        if !tyconv::path_text(p).contains('.') {
            tyconv::conv(cx, on, errors);
        }
    }
}

/// An impl's written bounds: each it states, what each says of associated types, and its
/// `where fields(T): Tr` bounds, which each of its methods takes on.
pub(super) fn impl_bounds(
    d: &Decls,
    cx: &mut TyCx,
    form: &forms::ImplForm,
    generics: &[Sym],
    hidden: &Hidden,
    errors: &mut Vec<Msg>,
) -> (Bounds, Bounds, Vec<FieldBound>) {
    let mut ibounds = Vec::new();
    // What a bound's trait says of its associated types: the impl that chose them met it, so
    // the impl's fns assume it and choosing this impl never asks it (R08.1.9, decision 724).
    let mut implied = Vec::new();
    let mut nth: BTreeMap<u64, usize> = BTreeMap::new();
    for b in &form.bounds {
        let Some(i) = generics.iter().position(|g| *g == b.param).or_else(|| {
            let dotted = cx.syms.text(b.param).contains('.');
            unparam(cx, b, errors);
            dotted.then_some(0)
        }) else {
            continue;
        };
        if let Some(r) = trait_ref(cx, &b.tr, errors) {
            let j = nth.entry(b.param.0).or_insert(0);
            *j += bound_ref(
                d.cx(),
                r,
                i,
                (b.param, *j),
                hidden,
                (&mut ibounds, &mut implied),
            );
        }
    }
    let fields = field_bounds(cx, &form.field_bounds, generics, form.span, errors);
    (ibounds, implied, fields)
}

/// The written `where fields(T): Tr` bounds of a fn or impl at `span`, over `generics`.
pub(super) fn field_bounds(
    cx: &mut TyCx,
    written: &[(Sym, forms::BoundForm)],
    generics: &[Sym],
    span: Span,
    errors: &mut Vec<Msg>,
) -> Vec<FieldBound> {
    let mut fields = Vec::new();
    for (walk, b) in written {
        let i = generics.iter().position(|g| *g == b.param);
        if i.is_none() {
            let of = cx.syms.text(b.param).to_string();
            let text = format!("`fields({of})` walks `{of}`, which is no type parameter here");
            let span = b.on.as_ref().map_or(span, |t| t.syntax().span());
            let msg = Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, text);
            errors.push(Msg::at(cx.item.at(span), msg));
        }
        if let (Some(param), Some(tr)) = (i, field_trait_ref(cx, &b.tr, errors)) {
            let (walk, at) = (*walk, cx.item.at(span));
            fields.push(FieldBound {
                param,
                tr,
                walk,
                at,
            });
        }
    }
    fields
}

/// A field-wise bound of a fn from the `from`-th on whose `name(..)` is not the `fields` walk
/// where the fn is declared is E0204; collection asks once every fn and role is in.
pub(super) fn check_walks(d: &mut Decls, from: usize) {
    let walk = d.roles.fields.map(Named::Fn);
    let mut errors = Vec::new();
    for r in from..d.fns.len() {
        let f = &d.fns[d.fns.id_at(r)];
        for b in &f.field_bounds {
            if walk.is_none() || d.views[f.module.0].get(&b.walk).copied() != walk {
                let text = d.syms.text(b.walk);
                let text = format!("`{text}(..)` in a where bound is not the `fields` walk");
                let msg = Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, text);
                errors.push(Msg::at(b.at.clone(), msg));
            }
        }
    }
    d.errors.extend(errors);
}

/// `where fields(T): Tr` (R08.2.13): `T` is the fn's `param`-th type parameter. `walk` is the
/// name the bound calls its walk by, written at `at`; collection checks it is the `fields` walk.
#[derive(Clone, PartialEq, Debug)]
pub struct FieldBound {
    pub param: usize,
    pub tr: TraitRef,
    pub walk: Sym,
    pub at: SourceId,
}

/// A field-wise bound's trait (check.md 5.3a): a `fields(U)` argument, as in
/// `fields(Ms): FromOp<fields(T)>`, is `U`'s field at the walk that meets the bound.
pub(super) fn field_trait_ref(
    cx: &mut TyCx,
    t: &TyForm,
    errors: &mut Vec<Msg>,
) -> Option<TraitRef> {
    let walked = |cx: &TyCx, a: &GenericArg| {
        let GenericArg::Type(Type::Path(q)) = a else {
            return None;
        };
        let (_, of) = forms::bounds::walked_param(q)?;
        let i = (cx.generics.iter()).position(|g| cx.syms.get(&of) == Some(*g))?;
        Some(Ty::Walked(Box::new(tyconv::param(cx, i)), 0))
    };
    let TyForm::Written(Type::Path(p)) = t else {
        return tyconv::trait_ref(cx, t, errors);
    };
    let args = tyconv::generic_args(p);
    if !args.iter().any(|a| walked(cx, a).is_some()) {
        return tyconv::trait_ref(cx, t, errors);
    }
    let text = tyconv::path_text(p);
    let tr = tyconv::trait_named(cx, cx.syms.get(&text), text, errors)?;
    let args = (args.iter())
        .map(|a| walked(cx, a).unwrap_or_else(|| tyconv::conv_arg(cx, a, errors)))
        .collect();
    Some(TraitRef { tr, args })
}
