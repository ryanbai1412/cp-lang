//! Run-time ends inside types.
use super::*;

/// Whether a range's ends are known as the program runs: a top-level `let`, a value
/// parameter (`0..P` of `Mod<P>`) or a constant one is given.
pub(crate) fn ends_known(
    lo: &cpl_ty::ty::End,
    hi: &cpl_ty::ty::End,
    shallow: impl Fn(&Ty) -> Ty,
    params: &[usize],
) -> bool {
    use cpl_ty::ty::End;
    [lo, hi].iter().any(|e| match e {
        End::Global { .. } => true,
        End::Of(t) => {
            let t = shallow(t);
            value_end(&t, params) || matches!(t, Ty::Const(_))
        }
        End::Lit(_) => false,
    })
}

/// `P` in a range's end, already resolved, where `P` is one of the checked fn's value
/// parameters `params`.
pub(crate) fn value_end(t: &Ty, params: &[usize]) -> bool {
    matches!(t, Ty::Param(p) if params.contains(p))
}
