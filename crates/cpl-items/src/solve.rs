//! The searches over declarations that a body's check asks (items.md `solve`, `result_type`):
//! which bounds a bound brings, which blanket impls a parameter's bounds meet, which impl a
//! type's head picks, and which `-> _` fns infer their results together. None reads a body.

use crate::decls::{ImplDecl, ImplIdx, Impls, TraitRef};
use crate::views::Items;
use cpl_ty::ty::{FnId, Subst, TraitId, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// `traits` of `self_ty` with the supertraits each brings, transitively and once each (R08.1.1).
pub fn with_supers(items: &dyn Items, self_ty: &Ty, mut traits: Vec<TraitRef>) -> Vec<TraitRef> {
    let mut k = 0;
    while k < traits.len() {
        let r = crate::decls::with_defaults(items, traits[k].clone(), self_ty);
        let tys: Vec<Ty> = std::iter::once(self_ty.clone()).chain(r.args).collect();
        for sup in &items.t(r.tr).supers {
            let sub = Subst {
                tys: &tys,
                sets: &[],
            };
            let s = TraitRef {
                tr: sup.tr,
                args: sup.args.iter().map(|t| sub.ty(t)).collect(),
            };
            if !traits.contains(&s) {
                traits.push(s);
            }
        }
        k += 1;
    }
    // A supertrait written without its associated types is the bound that names them, else
    // takes their defaults (decision 724).
    let whole = |t: &TraitRef| t.args.len() >= items.t(t.tr).defaults.len();
    let open: Vec<TraitRef> = traits.iter().filter(|t| !whole(t)).cloned().collect();
    traits.retain(whole);
    for s in open {
        if (traits.iter()).any(|t| t.tr == s.tr && t.args.starts_with(&s.args)) {
            continue;
        }
        let s = crate::decls::with_defaults(items, s, self_ty);
        if !traits.contains(&s) {
            traits.push(s);
        }
    }
    traits
}

/// Whether a type parameter bounded by `have` meets `tr` through blanket impls whose bounds it
/// meets: `impl<D: Domain> Eq for D` gives every `D: Domain` its `==`. Blankets chain:
/// `impl<D: Domain + Eq> Ord for D` holds once `Eq` has been given.
pub fn blanket_holds(items: &dyn Items, mut have: Vec<TraitId>, tr: TraitId) -> bool {
    let unheaded = items.impl_traits(&Ty::Param(0));
    let blankets: Vec<&ImplDecl> = (unheaded.iter())
        .flat_map(|&t| items.impls_by_trait_head(t, None))
        .map(|&k| items.imp(k))
        .filter(|im| im.trait_.args.is_empty() && matches!(im.for_, Ty::Param(_)))
        .collect();
    loop {
        if have.contains(&tr) {
            return true;
        }
        let given: Vec<TraitId> = (blankets.iter())
            .filter(|im| !have.contains(&im.trait_.tr))
            .filter(|im| {
                (im.bounds.iter())
                    .filter(|(k, _)| im.for_ == Ty::Param(*k))
                    .all(|(_, b)| have.contains(&b.tr))
            })
            .map(|im| im.trait_.tr)
            .collect();
        if given.is_empty() {
            return false;
        }
        have.extend(given);
    }
}

/// The one impl of `r` for a struct whose arguments are still open, by its head alone.
pub fn head_impl(impls: &Impls<'_>, t: &Ty, r: &TraitRef) -> Option<(ImplIdx, Vec<Ty>)> {
    let headed = |im: &ImplDecl| !im.blanket() && impls.fits_impl(im, t).is_some();
    if (impls.impls_fitting(r.tr, t))
        .filter(|im| headed(im))
        .count()
        != 1
    {
        return None;
    }
    let any = TraitRef {
        tr: r.tr,
        args: Vec::new(),
    };
    (impls.best(t, &any).into_iter()).find(|(k, _)| !impls.imp(*k).blanket())
}

/// The sets of `_`-result fns that reach themselves through `calls` (R02.9.7): each strongly
/// connected set with a call inside it, its fns in `at` order, the sets in their first fn's.
pub fn result_sccs<S, K: Ord>(calls: &[(FnId, S, FnId)], at: impl Fn(FnId) -> K) -> Vec<Vec<FnId>> {
    let reach = |from: FnId| {
        let (mut seen, mut todo) = (BTreeSet::new(), vec![from]);
        while let Some(g) = todo.pop() {
            for (_, _, f) in calls.iter().filter(|c| c.0 == g) {
                if seen.insert(*f) {
                    todo.push(*f);
                }
            }
        }
        seen
    };
    let reached: BTreeMap<FnId, BTreeSet<FnId>> = calls.iter().map(|c| (c.0, reach(c.0))).collect();
    let mut placed: BTreeSet<FnId> = BTreeSet::new();
    let mut out: Vec<Vec<FnId>> = Vec::new();
    for (f, r) in &reached {
        if !r.contains(f) || placed.contains(f) {
            continue;
        }
        let back = |g: &&FnId| reached.get(*g).is_some_and(|rg| rg.contains(f));
        let mut set: Vec<FnId> = r.iter().filter(back).copied().collect();
        set.sort_by_key(|g| at(*g));
        placed.extend(set.iter().copied());
        out.push(set);
    }
    out.sort_by_key(|set| set.first().map(|g| at(*g)));
    out
}

impl Impls<'_> {
    /// The trait arguments of `tr` that `t`'s one impl of it gives: `[]` for `impl Op for S`,
    /// `[Int]` for `impl Op<Int> for S`. None with no impl, or with impls at several arguments.
    pub fn trait_args(&self, t: &Ty, tr: TraitId) -> Option<Vec<Ty>> {
        if self.items.t(tr).defaults.is_empty() {
            return self.has_impl(t, tr).then(Vec::new);
        }
        let mut args = (self.impls_fitting(tr, t)).filter_map(|im| {
            let tys = self.fits_impl(im, t)?;
            let sub = Subst {
                tys: &tys,
                sets: &[],
            };
            Some(im.trait_.args.iter().map(|a| sub.ty(a)).collect::<Vec<_>>())
        });
        let one = args.next()?;
        args.all(|a| a == one).then_some(one)
    }
}

#[cfg(test)]
mod tests {
    use super::result_sccs;
    use cpl_base::ids::ItemNo;
    use cpl_ty::ty::FnId;

    #[test]
    fn fns_that_reach_each_other_infer_together_and_a_lone_caller_does_not() {
        let f = |i: u64| FnId(ItemNo(i));
        let calls = [
            (f(1), (), f(2)),
            (f(2), (), f(1)),
            (f(3), (), f(1)),
            (f(4), (), f(4)),
        ];
        assert_eq!(
            result_sccs(&calls, |g| g.0 .0),
            vec![vec![f(1), f(2)], vec![f(4)]]
        );
    }
}
