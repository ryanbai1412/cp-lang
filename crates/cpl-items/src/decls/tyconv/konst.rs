//! Constant integers a range type or a count is written with.

use super::*;

/// The integer a constant expression is: literals, `+ - *`, and a `const` written as one
/// (`0..=CAP` with `const CAP = 2_000_000_000`).
pub(crate) fn const_int(cx: &TyCx, e: &Expr) -> Option<i64> {
    const_value(e, &|t: &SyntaxToken| {
        let Some(Named::Const(c)) = cx.names.named(cx.syms.get(t.text())?) else {
            return None;
        };
        let k = const_init(cx, c, 0)?;
        scope::see_value(cx, t, scope::TypeName::Const(c));
        Some(k)
    })
}

/// The integer constant `c` holds, through the constants its initializer names, as
/// `const FULL = (1 << L) - 1` does; `depth` stops a cycle.
fn const_init(cx: &TyCx, c: ConstId, depth: usize) -> Option<i64> {
    if depth > 64 {
        return None;
    }
    let init = cx.env.node(&cx.env.konst(c).init).and_then(Expr::cast)?;
    const_value(&init, &|t: &SyntaxToken| {
        let Some(Named::Const(d)) = cx.names.named(cx.syms.get(t.text())?) else {
            return None;
        };
        const_init(cx, d, depth + 1)
    })
}

/// The integer a constant expression of literals is.
pub fn literal_int(e: &Expr) -> Option<i64> {
    const_value(e, &|_| None)
}
