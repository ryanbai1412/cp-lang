//! Unary `+`: the number it is written on (R01.5, decision 98).
use super::*;

impl Infer<'_> {
    /// `+x` is `x`, for a number only.
    pub(super) fn unary_plus(&mut self, x: &next::Expr, want: Option<&Ty>, span: Span) -> TExpr {
        let v = self.expr(x, want);
        match self.shallow(&v.ty) {
            Ty::Int | Ty::U64 | Ty::F64 | Ty::I128 | Ty::Error(_) => v,
            Ty::Var(_) => self.coerce(v, &Ty::Int, Why::Prefix(UnOp::Pos)),
            t => {
                let text = self
                    .text(Span::new(span.start + 1, span.end))
                    .trim()
                    .to_string();
                let shown = format!("`{}`", self.show(&t));
                let said = self.fail(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::TYPE_MISMATCH,
                        cpl_diag::msgs::check::TYPE_MISMATCH_UNARY_NEEDS_A_NUMBER
                            .say(&[&text, &shown]),
                    ),
                );
                Self::error_said(span, said)
            }
        }
    }
}
