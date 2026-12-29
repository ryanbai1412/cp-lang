//! Operands an operator refuses: said, with the operator they meant where one fits.
use super::*;

impl Infer<'_> {
    /// `op` on an `lt` and an `rt`, which do not combine: said, and the error.
    pub(super) fn cant_combine(
        &mut self,
        op: BinOp,
        lt: &Ty,
        rt: &Ty,
        span: Span,
        help: Option<String>,
    ) -> TExpr {
        let a = |t: &Ty| match self.show(t) {
            t if t.starts_with(['A', 'E', 'I', 'O', 'U']) => format!("an `{t}`"),
            t => format!("a `{t}`"),
        };
        let text = cpl_diag::msgs::check::BAD_OPERANDS_CAN_T_COMBINE_AND.say(&[
            &op.to_string(),
            &a(lt),
            &a(rt),
        ]);
        let msg = Msg::verdict(cpl_diag::codes::BAD_OPERANDS, text);
        let said = self.fail_help(span, msg, help);
        Self::error_said(span, said)
    }
    /// `&`, `|` and `^` are integer operators; on a `Bool` the error names the `Bool` one
    /// (R01.5.9).
    pub(super) fn bool_bits(&mut self, op: BinOp, l: &TExpr, r: &TExpr, span: Span) -> TExpr {
        let a = |t: String| match t.starts_with(['A', 'E', 'I', 'O', 'U']) {
            true => format!("an {t}"),
            false => format!("a {t}"),
        };
        let (lt, rt) = (a(self.show(&l.ty)), a(self.show(&r.ty)));
        let text =
            cpl_diag::msgs::check::BAD_OPERANDS_CAN_T_COMBINE_AND.say(&[&op.to_string(), &lt, &rt]);
        let (help, bool_op) = if op == BinOp::BitXor {
            (cpl_diag::habits::BAD_OPERANDS_3.say(&[]), "!=")
        } else if op == BinOp::BitAnd {
            ("on `Bool`s, `&` is `and`".to_string(), "and")
        } else {
            ("on `Bool`s, `|` is `or`".to_string(), "or")
        };
        let mut msg = Msg::verdict(cpl_diag::codes::BAD_OPERANDS, text);
        if [&l.ty, &r.ty].iter().all(|t| self.shallow(t) == Ty::Bool) {
            let new = format!("{} {bool_op} {}", self.text(l.span), self.text(r.span));
            msg.fixes.push(cpl_base::msg::Fix {
                title: format!("write `{new}`"),
                edits: vec![(self.b.item.at(span), new)],
            });
        }
        let said = self.fail_help(span, msg, Some(help));
        Self::error_said(span, said)
    }
}
