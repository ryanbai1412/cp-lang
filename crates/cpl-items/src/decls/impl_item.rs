//! A trait impl's own parts, built reading the scope only: what its head says and its fns
//! (items.md 7(n)). Whether the impl coheres with the others is the scope's, in `trait_impl`.

use super::build::SigCx;
use super::forms::FnForm;
use super::forms::ImplForm;
use super::trait_impl::in_impl_terms;
use super::tyconv::{self, conv_form, TyCx};
use super::*;

/// The trait's signature for an impl's fn, in the impl's terms: what an untyped parameter or a
/// missing result means (R08.1.2).
pub(super) struct TraitSig {
    pub(super) self_mode: SelfMode,
    pub(super) params: Vec<Ty>,
    pub(super) ret: Ty,
    /// The trait fn's own set parameters, the impl's fn's after the impl's.
    pub(super) sets: usize,
    /// The trait fn's result slots, which `ret` names.
    pub(super) ret_sets: usize,
    /// What the trait fn's result lends, which an impl's fn writing no result keeps.
    pub(super) lends: Option<Vec<usize>>,
}

/// Where an impl's fns are built: the impl, its trait, its type and its own parameters.
#[derive(Clone, Copy)]
pub(super) struct ImplAt<'a> {
    pub(super) id: ImplId,
    pub(super) tref: &'a TraitRef,
    pub(super) for_: &'a Ty,
    pub(super) generics: &'a [Sym],
    pub(super) n_sets: usize,
}

/// An impl's fns, each built reading the scope only, against its trait fn's signature in the
/// impl's terms (items.md 7(n)).
pub(super) fn impl_fns<'f>(
    cx: SigCx,
    io: &mut ItemOut,
    mid: ModId,
    at: ImplAt,
    forms: impl Iterator<Item = &'f FnForm>,
) -> Vec<(Sym, FnOut)> {
    let mut out = Vec::new();
    for m in forms {
        let sig = cx.items.t(at.tref.tr).methods.get(&m.name).map(|&tm| {
            let td = cx.items.f(tm);
            let tys = in_impl_terms(td, at.for_, &at.tref.args, at.generics.len());
            let sets: Vec<SetTy> = (0..td.n_sets)
                .map(|j| SetTy::Param(at.n_sets + j))
                .collect();
            let sub = Subst {
                tys: &tys,
                sets: &sets,
            };
            TraitSig {
                sets: td.n_sets,
                self_mode: td.self_mode,
                params: td.params.iter().map(|p| sub.ty(&p.ty)).collect(),
                ret: sub.ty(&td.ret),
                ret_sets: td.n_ret_sets,
                lends: td.lends.clone(),
            }
        });
        let within = Within {
            owner: Some(Owner::Impl(at.id)),
            generics: at.generics,
            sets: at.n_sets,
            self_ty: Some(at.for_.clone()),
            sig,
        };
        out.push((m.name, add_fn(cx, io, mid, m, within)));
    }
    out
}

impl Decls {
    /// Folds an impl's fns in: the impl's parameters come first in each fn's, with its bounds.
    pub(super) fn absorb_impl_fns(
        &mut self,
        tr: TraitId,
        fns: Vec<(Sym, FnOut)>,
        bounds: &[(usize, TraitRef)],
        implied: &[(usize, TraitRef)],
        fields: &[FieldBound],
    ) -> crate::sym::SymMap<FnId> {
        let mut methods = crate::sym::SymMap::default();
        let mut adapters = Vec::new();
        for (name, out) in fns {
            let fid = out.id;
            self.absorb_fn(out);
            let f = &mut self.fns[fid];
            f.bounds.extend(bounds.iter().cloned());
            f.implied.extend(implied.iter().cloned());
            f.field_bounds.extend(fields.iter().cloned());
            methods.insert(name, fid);
            if !f.params.is_empty() && f.params.iter().all(|p| p.default.is_some()) {
                if let Some(&base) = self.traits[tr].methods.get(&name) {
                    let required = &self.fns[base];
                    if required.self_mode == SelfMode::None
                        && required.params.is_empty()
                        && required.ret == Ty::Param(0)
                    {
                        adapters.push((name, fid));
                    }
                }
            }
        }
        // Allocate adapters after the written methods, whose ids were
        // reserved together. Generic dispatch always uses the trait arity.
        for (name, method) in adapters {
            methods.insert(name, self.default_adapter(method));
        }
        methods
    }

    fn default_adapter(&mut self, method: FnId) -> FnId {
        let written = &self.fns[method];
        let mut adapter = written.clone();
        adapter.params.clear();
        adapter.body = Body::Synth(crate::SynthBody::WithDefaults(method));
        adapter.shape = Shape::default();
        adapter.fast = None;
        adapter.intrinsic = None;
        let item = adapter.item.clone();
        let fns = self.item_fns.entry(item.clone()).or_default();
        adapter.at = fns.len() as u32;
        let id = self.fns.push(&item, adapter);
        fns.push(id);
        id
    }
}

/// What [`impl_head`] reads.
pub(super) struct ImplHead {
    pub(super) generics: Vec<Sym>,
    pub(super) arg_range: Option<usize>,
    pub(super) for_: Ty,
    pub(super) head: Ty,
    pub(super) tref: Option<TraitRef>,
    pub(super) start: SourceId,
    pub(super) said: HeadSaid,
    pub(super) ibounds: Vec<(usize, TraitRef)>,
    pub(super) implied: Vec<(usize, TraitRef)>,
    pub(super) ifields: Vec<FieldBound>,
    pub(super) fn_bounds: Vec<(usize, TraitRef)>,
    pub(super) n_sets: usize,
    pub(super) seen: TypeNames,
}

/// What an impl's head says beyond its types: where each associated type is written, those it
/// leaves out, each defaulted one it overrides as the trait's parameter it is, and its errors.
#[derive(Default)]
pub(super) struct HeadSaid {
    pub(super) assoc_at: Vec<SourceId>,
    pub(super) missing: Vec<String>,
    pub(super) overridden: Vec<(usize, String, SourceId)>,
    pub(super) errors: Vec<Msg>,
}

/// Trait ref `r` with the associated types an impl writes, or the trait's defaults, as its last
/// arguments: `type Arc = A` (R08.1.9).
pub(super) fn assoc_args(
    sc: SigCx,
    cx: &mut TyCx,
    (form, prior): (&ImplForm, usize),
    for_: &Ty,
    mut r: TraitRef,
    said: &mut HeadSaid,
) -> TraitRef {
    let item = &cx.item.clone();
    let start = item.at(Span::new(form.span.start, form.span.start));
    let t = sc.items.t(r.tr);
    let (assoc, n) = (&t.assoc, t.input_count());
    if r.args.len() >= n {
        r.args.truncate(n);
        for (k, a) in assoc.iter().enumerate() {
            let written = form
                .assoc
                .iter()
                .find(|(name, ..)| sc.syms.text(*name) == a);
            said.assoc_at
                .push(written.map_or(start.clone(), |(_, sp, _)| {
                    item.at(Span::new(sp.start, sp.start))
                }));
            let default = t.defaults[n + k].clone();
            match (written, default) {
                (Some((.., t)), default) => {
                    if let (Some((_, sp, _)), Some(_)) = (written, default) {
                        let at = item.at(Span::new(sp.start, sp.start));
                        said.overridden.push((n + k + 1, a.clone(), at));
                    }
                    r.args.push(conv_form(cx, t, &mut said.errors));
                }
                (None, Some(t)) => {
                    let mut tys = vec![for_.clone()];
                    tys.extend(r.args.iter().cloned());
                    r.args.push(
                        Subst {
                            tys: &tys,
                            sets: &[],
                        }
                        .ty(&t),
                    );
                }
                (None, None) => {
                    let tname = &t.name;
                    let k = prior + said.missing.len();
                    said.missing.push(format!(
                        "`impl {tname}` does not say its associated type `{a}` (R08.1.9)"
                    ));
                    r.args.push(Ty::Error(tyconv::decls_said(item, k)));
                }
            }
        }
    }
    r
}

/// The bounds an impl's fns assume: the impl's own, and more.
pub(super) fn impl_fn_bounds(
    sc: SigCx,
    ibounds: &[(usize, TraitRef)],
    ranges: [Option<usize>; 2],
    for_: &Ty,
) -> Vec<(usize, TraitRef)> {
    // A range type is a domain with an order (R04.2.31), so `Self` in a `_..=_` impl's fns
    // meets `Domain` and `Ordered`; the impl itself is not bound by them.
    let mut fn_bounds = ibounds.to_vec();
    for i in ranges.into_iter().flatten() {
        let roles = [Role::Positions, Role::Order].map(|r| sc.roles.role_trait(r));
        for tr in roles.into_iter().flatten() {
            let r = TraitRef {
                tr,
                args: Vec::new(),
            };
            fn_bounds.push((i, r));
        }
    }
    // An impl is only ever of a type its struct admits, so its fns assume the struct's bounds
    // on the parameters its head passes on, as the struct's own methods do, unless the impl
    // bounds that parameter by the trait itself (R08.1.13).
    if let Ty::Struct(s, args, sets) = &for_ {
        let sub = Subst { tys: args, sets };
        for (j, r) in &sc.items.s(*s).bounds {
            if let Some(Ty::Param(i)) = args.get(*j) {
                let args = r.args.iter().map(|t| sub.ty(t)).collect();
                if !fn_bounds.iter().any(|(p, t)| p == i && t.tr == r.tr) {
                    fn_bounds.push((*i, TraitRef { tr: r.tr, args }));
                }
            }
        }
    }
    fn_bounds
}

/// Each trait an impl's bounds name, with the parameter it bounds, for its hidden parameters.
pub(super) fn bound_heads(
    sc: SigCx,
    syms: &dyn crate::sym::SymLookup,
    names: &dyn Fn(Sym) -> Option<Named>,
    form: &ImplForm,
) -> Vec<(Sym, usize, TraitId, usize)> {
    let mut heads = Vec::new();
    for b in &form.bounds {
        if let Some((n, k)) = bound_trait(syms, &b.tr) {
            if let Some(Named::Trait(t)) = names(n) {
                super::bounds::push_heads(sc, &mut heads, b.param, t, k);
            }
        }
    }
    heads
}
