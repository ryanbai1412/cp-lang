//! Run-time ends inside types, and the closed bodies a range proof may not reach.
use super::*;

/// Whether a range's ends are known as the program runs: a top-level `let`, a value
/// parameter (`0..P` of `Mod<P>`) or a constant one is given.
pub(crate) fn ends_known(
    lo: &cpl_next_ty::ty::End,
    hi: &cpl_next_ty::ty::End,
    shallow: impl Fn(&Ty) -> Ty,
    params: &[usize],
) -> bool {
    use cpl_next_ty::ty::End;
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

/// Whether `x` is a variable of a body in `closed` (ordered, disjoint).
pub(crate) fn in_closed(closed: &[std::ops::Range<usize>], x: usize) -> bool {
    let k = closed.partition_point(|r| r.end <= x);
    closed.get(k).is_some_and(|r| r.contains(&x))
}

/// Records body `r` as checked to its end; the bodies checked inside it are part of it.
pub(crate) fn close(closed: &mut Vec<std::ops::Range<usize>>, r: std::ops::Range<usize>) {
    while closed.last().is_some_and(|l| l.start >= r.start) {
        closed.pop();
    }
    closed.push(r);
}

#[cfg(test)]
mod closed_bodies {
    use super::{close, in_closed};

    #[test]
    fn a_body_closed_around_others_holds_their_variables_and_its_own() {
        let mut closed = Vec::new();
        close(&mut closed, 0..3);
        close(&mut closed, 5..7);
        close(&mut closed, 8..9);
        close(&mut closed, 4..10);
        assert_eq!(closed, vec![0..3, 4..10]);
        let held: Vec<usize> = (0..11).filter(|&x| in_closed(&closed, x)).collect();
        assert_eq!(held, vec![0, 1, 2, 4, 5, 6, 7, 8, 9]);
    }
}
