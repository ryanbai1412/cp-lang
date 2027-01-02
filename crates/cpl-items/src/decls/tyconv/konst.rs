//! Constant integers a range type or a count is written with.

use super::*;

/// The integer a constant expression is: literals, `+ - *`, and a `const` written as one
/// (`0..=CAP` with `const CAP = 2_000_000_000`).
pub(crate) fn const_int(cx: &TyCx, e: &Expr) -> Option<i64> {
    let mut values = std::collections::BTreeMap::new();
    const_value(e, &mut |t: &SyntaxToken| {
        let Some(Named::Const(c)) = cx.names.named(cx.syms.get(t.text())?) else {
            return None;
        };
        let k = const_init(cx, c, &mut values)?;
        scope::see_value(cx, t, scope::TypeName::Const(c));
        Some(k)
    })
}

/// Suspend an initializer at its first unknown dependency. A pending entry
/// marks an ancestor, so reading it again fails the fold on a cycle. Completed
/// values are shared across every branch of the range expression.
fn const_init(
    cx: &TyCx,
    root: ConstId,
    values: &mut std::collections::BTreeMap<cpl_base::ids::ItemNo, Option<i64>>,
) -> Option<i64> {
    if let Some(value) = values.get(&root.0) {
        return *value;
    }
    let mut pending = vec![root];
    while let Some(&c) = pending.last() {
        values.insert(c.0, None);
        let init = cx.env.node(&cx.env.konst(c).init).and_then(Expr::cast)?;
        let mut dependency = None;
        let value = const_value(&init, &mut |t| {
            let Named::Const(d) = cx.names.named(cx.syms.get(t.text())?)? else {
                return None;
            };
            match values.get(&d.0) {
                Some(value) => *value,
                None => {
                    dependency = Some(d);
                    None
                }
            }
        });
        if let Some(d) = dependency {
            pending.push(d);
        } else {
            values.insert(c.0, Some(value?));
            pending.pop();
        }
    }
    values[&root.0]
}

/// The integer a constant expression of literals is.
pub fn literal_int(e: &Expr) -> Option<i64> {
    const_value(e, &mut |_| None)
}

/// Resolve literal defaults without checking a body while collecting signatures.
/// The constructor checks the expression against this type as for a written field.
pub(super) fn default_type(cx: &TyCx, e: &Expr) -> Option<Ty> {
    if let Expr::Paren(p) = e {
        return default_type(cx, &p.inner()?);
    }
    if let Expr::Prefix(p) = e {
        if p.op()?.kind() == TokenKind::Minus {
            return default_type(cx, &p.operand()?);
        }
    }
    let Expr::Literal(l) = e else { return None };
    let t = l.token()?;
    let kind = t.kind();
    if kind == TokenKind::Int {
        Some(Ty::Int)
    } else if kind == TokenKind::Float {
        Some(if cpl_syntax::literal::exponent_int(t.text()).is_some() {
            Ty::Int
        } else {
            Ty::F64
        })
    } else if matches!(kind, TokenKind::True | TokenKind::False) {
        Some(Ty::Bool)
    } else if kind == TokenKind::Char {
        Some(Ty::Char)
    } else if matches!(
        kind,
        TokenKind::Str | TokenKind::StrText | TokenKind::RawStr
    ) {
        Some(Ty::Struct(cx.env.role_struct(Role::Str)?, vec![], vec![]))
    } else {
        None
    }
}
