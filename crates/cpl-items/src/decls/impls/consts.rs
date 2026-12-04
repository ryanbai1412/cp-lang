//! Constant type arguments compared by their values, on the impl's side as on the type's
//! (decision 688).
use super::*;

/// The value of each constant type argument written by name, which the driver works out once
/// (decision 688). Impl lookup compares constant arguments by it, on the impl's side as on the
/// type's: `Mod<P>` with `P = 7` fits `impl Tr for Mod<7>`, and `Mod<7>` fits `impl Tr for Mod<P>`.
pub trait ConstInts {
    /// The `Int` the constant expression at `at` is, when it has one now.
    fn int(&self, at: &SourceId) -> Option<i64>;
}

/// The `Int` constant argument `c` is: its literal, or what `consts` says the expression is.
pub fn const_int(consts: Option<&dyn ConstInts>, c: &ConstArg) -> Option<i64> {
    match c {
        ConstArg::Int(k) => Some(*k),
        ConstArg::At(at) => consts.and_then(|v| v.int(at)),
    }
}

/// Whether `a`, a constant or a range of constant ends, is `b`, each constant read by its value.
pub(super) fn same_constants(c: Option<&dyn ConstInts>, a: &Ty, b: &Ty) -> bool {
    if let (Ty::Const(x), Ty::Const(y)) = (a, b) {
        return same_const(c, x, y);
    }
    if let (
        Ty::RangeEnds {
            lo: l1,
            hi: h1,
            inclusive: i1,
        },
        Ty::RangeEnds {
            lo: l2,
            hi: h2,
            inclusive: i2,
        },
    ) = (a, b)
    {
        return i1 == i2 && same_end(c, l1, l2) && same_end(c, h1, h2);
    }
    a == b
}

/// Whether two constant arguments are one value, each read as [`const_int`] reads it.
fn same_const(c: Option<&dyn ConstInts>, a: &ConstArg, b: &ConstArg) -> bool {
    a == b || const_int(c, a).is_some_and(|k| const_int(c, b) == Some(k))
}

/// Whether two range ends are one value: `1..=P` and `1..=7` with `P = 7` are one range.
fn same_end(c: Option<&dyn ConstInts>, a: &End, b: &End) -> bool {
    let value = |e: &End| match e {
        End::Lit(k) => Some(*k),
        End::Of(t) => match &**t {
            Ty::Const(k) => const_int(c, k),
            t => t.singleton(),
        },
        End::Global { .. } => None,
    };
    a == b || value(a).is_some_and(|k| value(b) == Some(k))
}
