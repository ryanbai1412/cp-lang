//! Whether an impl's parameter, chosen for an associated type, has the trait that type's bound
//! names (R08.1.1).
use super::*;

/// Parameter `i` has `want` by its own bound, as `G.Arc` by what `G`'s trait bounds its `Arc`
/// by, or by a blanket impl its bounds meet.
pub(super) fn param_meets(impls: &Impls<'_>, im: &ImplDecl, i: usize, want: TraitId) -> bool {
    let has =
        |tr: TraitId| (im.bounds.iter()).any(|(j, r)| *j == i && implies(impls.items, r.tr, tr));
    let projected = (im.bounds.iter()).any(|(_, r)| {
        (impls.items.t(r.tr).assoc_bounds.iter()).any(|(b, bb)| {
            r.args.get(b - 1) == Some(&Ty::Param(i)) && implies(impls.items, bb.tr, want)
        })
    });
    has(want)
        || projected
        || (impls
            .ranked_impls(want)
            .map(|(k, _)| k)
            .collect::<Vec<_>>()
            .into_iter())
        .any(|o| {
            let Ty::Param(k) = impls.imp(o).for_ else {
                return false;
            };
            (impls.imp(o).bounds.iter())
                .filter(|(j, _)| *j == k)
                .all(|(_, r)| has(r.tr))
        })
}
