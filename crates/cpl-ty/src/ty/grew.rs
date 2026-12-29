//! Whether a recursion through walks grows its type arguments (R08.2.13).
use super::*;

/// Whether a recursion through walks grew its type arguments: one of them holds, inside it, what
/// it was, built from other types, where the fn was reached before: each round walks a larger
/// type (R08.2.13). A type built from none, like `()` closing a pack, grows nothing.
pub fn grew(t: &[Ty], t0: &[Ty]) -> bool {
    fn holds(t: &Ty, u: &Ty) -> bool {
        t == u
            || match t {
                Ty::Raw(e)
                | Ty::Ref(e)
                | Ty::Lent(e)
                | Ty::Mut(e)
                | Ty::Lends(e)
                | Ty::RangeTo(e, ..) => holds(e, u),
                Ty::Struct(_, ts, _) => ts.iter().any(|e| holds(e, u)),
                Ty::Fn(ps, r, _) => ps.iter().any(|e| holds(e, u)) || holds(r, u),
                Ty::Int
                | Ty::Range(..)
                | Ty::RangeOf(_)
                | Ty::AnyRange(_)
                | Ty::RangeEnds { .. }
                | Ty::Const(_)
                | Ty::Bool
                | Ty::Char
                | Ty::U64
                | Ty::I128
                | Ty::F64
                | Ty::Unit
                | Ty::Clo(_)
                | Ty::Param(_)
                | Ty::Field(..)
                | Ty::Walked(..)
                | Ty::Dom(_)
                | Ty::Var(_)
                | Ty::Error(_)
                | Ty::Hole => false,
            }
    }
    let compound = |u: &Ty| match u {
        Ty::Struct(_, ts, _) => !ts.is_empty(),
        Ty::Raw(_)
        | Ty::Ref(_)
        | Ty::Lent(_)
        | Ty::Mut(_)
        | Ty::Lends(_)
        | Ty::RangeTo(..)
        | Ty::Fn(..) => true,
        Ty::Int
        | Ty::Range(..)
        | Ty::RangeOf(_)
        | Ty::AnyRange(_)
        | Ty::RangeEnds { .. }
        | Ty::Const(_)
        | Ty::Bool
        | Ty::Char
        | Ty::U64
        | Ty::I128
        | Ty::F64
        | Ty::Unit
        | Ty::Clo(_)
        | Ty::Param(_)
        | Ty::Field(..)
        | Ty::Walked(..)
        | Ty::Dom(_)
        | Ty::Var(_)
        | Ty::Error(_)
        | Ty::Hole => false,
    };
    // Each argument holds its earlier one, and one is larger: a pack's walk that drops its
    // head while another argument holds a field is no growth.
    let pairs = || t.iter().zip(t0);
    pairs().all(|(t, u)| holds(t, u)) && pairs().any(|(t, u)| t != u && compound(u))
}
