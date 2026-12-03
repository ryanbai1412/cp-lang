//! A parameter's bounds as checking sees them: a bound through a trait alias is its
//! supertraits and its `where`s (R08.2.6), so checking never sees the alias.

use super::*;

/// Bound `tr` of `param`, written with `k` arguments, as the heads [`hidden_params`] reads: an
/// alias's are its supertraits', so `G: WeightedNext<V, W>` names `G.Arc` as `G: Next<V>` does.
pub(super) fn push_heads(
    traits: &Keyed<TraitId, TraitDecl>,
    heads: &mut Vec<(Sym, usize, TraitId, usize)>,
    param: Sym,
    tr: TraitId,
    k: usize,
) {
    let t = &traits[tr];
    if t.alias {
        for s in &t.supers {
            push_heads(traits, heads, param, s.tr, s.args.len());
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
    d: &Decls,
    mut r: TraitRef,
    i: usize,
    key: (Sym, usize),
    hidden: &Hidden,
    (out, implied): (&mut Bounds, &mut Bounds),
) -> usize {
    if d.traits[r.tr].alias {
        // An alias is its supertraits, then each `where` as a bound on the associated type it
        // names.
        let r = d.with_defaults(r, &Ty::Param(i));
        let t = &d.traits[r.tr];
        let sub = Subst {
            tys: &r.args,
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
                d,
                s,
                i,
                (key.0, key.1 + took),
                hidden,
                (&mut *out, &mut *implied),
            );
        }
        let mut tys = vec![Ty::Param(i)];
        tys.extend(r.args.iter().cloned());
        let sub = Subst {
            tys: &tys,
            sets: &[],
        };
        for (a, w) in &t.wheres {
            let arc = (out[start..].iter().filter(|(p, _)| *p == i)).find_map(|(_, s)| {
                let st = &d.traits[s.tr];
                let a = d.syms.text(*a);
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
                    d,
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
    let r = d.with_defaults(r, &Ty::Param(i));
    let mut tys = vec![Ty::Param(i)];
    tys.extend(r.args.iter().cloned());
    let sub = Subst {
        tys: &tys,
        sets: &[],
    };
    for (a, ab) in &d.traits[r.tr].assoc_bounds {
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
            if ab.args.len() == d.traits[ab.tr].defaults.len() {
                implied.push((ai, ab));
            }
        }
    }
    out.push((i, r));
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
            d,
            TraitRef { tr: *tr, args },
            i,
            key,
            hidden,
            (out, implied),
        );
    }
}
