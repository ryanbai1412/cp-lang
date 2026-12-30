//! An `assert`'s message: its text when it has no holes, else the call that builds it when
//! the assert fails (R09.3.7).

use super::*;

/// The text of an `assert`'s message, a string literal's text parts.
pub(super) fn assert_text(m: &next::Expr) -> Option<String> {
    let next::Expr::Literal(l) = m else {
        return None;
    };
    let tok = l.token()?;
    if !matches!(tok.kind(), cpl_syntax::TokenKind::Str) {
        return None;
    }
    let text = tok.text();
    let parts = cpl_syntax::literal::string_parts(text);
    let text_of = |p: &cpl_syntax::literal::StrPart| match p {
        cpl_syntax::literal::StrPart::Text(s) => {
            cpl_syntax::literal::unescape(&text[s.start as usize..s.end as usize])
        }
        cpl_syntax::literal::StrPart::Expr(_) => String::new(),
    };
    Some(parts.iter().map(text_of).collect())
}

impl Infer<'_> {
    /// The call that traps with message `m` when an `assert` fails: `m` has holes, so it is
    /// built only then, through the `@role(fail)` fn (R09.3.7).
    pub(super) fn failed_with(&mut self, m: &next::Expr, span: Span) -> Option<TExpr> {
        let v = self.expr(m, None);
        let fail = self.rows.role_fn(Role::Fail)?;
        let f = self.fnref(fail, Vec::new(), Vec::new(), span);
        let formals = self.formals(
            &Subst {
                tys: &f.targs,
                sets: &f.sets,
            },
            fail,
            self.items.f(fail),
        );
        let want = formals.first()?.ty.clone();
        self.oblige(&f, span);
        let v = self.coerce(v, &want, Why::Checked);
        let call = TK::Call {
            f,
            recv: None,
            args: vec![TArg::Value(v)],
        };
        Some(TExpr {
            kind: call,
            ty: Ty::Unit,
            span,
        })
    }
}
