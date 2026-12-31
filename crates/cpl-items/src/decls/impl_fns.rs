//! An impl's fns, built item-local against their trait fns' signatures, then folded in.

use super::forms::FnForm;
use super::trait_impl::in_impl_terms;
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
    d: &Decls,
    io: &mut ItemOut,
    mid: ModId,
    at: ImplAt,
    forms: impl Iterator<Item = &'f FnForm>,
) -> Vec<(Sym, FnOut)> {
    let mut out = Vec::new();
    for m in forms {
        let sig = d.traits[at.tref.tr].methods.get(&m.name).map(|&tm| {
            let td = d.f(tm);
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
        out.push((m.name, add_fn(d, io, mid, m, within)));
    }
    out
}

impl Decls {
    /// Folds an impl's fns in: the impl's parameters come first in each fn's, with its bounds.
    pub(super) fn absorb_impl_fns(
        &mut self,
        fns: Vec<(Sym, FnOut)>,
        bounds: &[(usize, TraitRef)],
        implied: &[(usize, TraitRef)],
        fields: &[FieldBound],
    ) -> crate::sym::SymMap<FnId> {
        let mut methods = crate::sym::SymMap::default();
        for (name, out) in fns {
            let fid = out.id;
            self.absorb_fn(out);
            let f = &mut self.fns[fid];
            f.bounds.extend(bounds.iter().cloned());
            f.implied.extend(implied.iter().cloned());
            f.field_bounds.extend(fields.iter().cloned());
            methods.insert(name, fid);
        }
        methods
    }
}
