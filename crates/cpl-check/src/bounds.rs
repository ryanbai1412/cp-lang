//! A range literal where a value query wants `Bounds<K>` (decision 812): each end is open,
//! in or out, and nothing fills an open one, unlike a `Range<D>` over positions (R04.4.8).
use super::range::through;
use super::*;
use cpl_items::decls::Role;

impl Infer<'_> {
    /// `K`, when `want` is the `Bounds<K>` std's `@role(bounds_literal)` fn builds.
    pub(super) fn bounds_wanted(&self, want: Option<&Ty>) -> Option<Ty> {
        let f = self.rows.role_fn(Role::BoundsLiteral)?;
        let Ty::Struct(b, _, _) = &self.items.f(f).ret else {
            return None;
        };
        let Ty::Struct(d, k, _) = self.shallow_ref(want?) else {
            return None;
        };
        (d == b && k.len() == 1).then(|| k[0].clone())
    }

    /// `lo..hi`, `lo..=hi`, `..hi`, `lo..` or `..` where `Bounds<K>` is wanted: each end given
    /// is a `K`, each one left out is `None`.
    pub(super) fn bounds_value(
        &mut self,
        (lo, hi): (Option<&next::Expr>, Option<&next::Expr>),
        inclusive: bool,
        k: Ty,
        span: Span,
    ) -> TExpr {
        let opt = self.optional_ty(k.clone(), span);
        let ends = [lo, hi].map(|e| match e {
            Some(e) => {
                let v = self.expr_to(e, &k, Why::Checked);
                self.some(v, opt.clone())
            }
            None => self.none_value(Some(&opt), span),
        });
        let mut args = Vec::from(ends);
        if let Some(said) = self.error_in(&args) {
            return Self::error_said(span, said);
        }
        args.push(through(inclusive, span));
        let f = self.rows.role_fn(Role::BoundsLiteral);
        self.marked_call(f, "bounds_literal", args, span)
    }

    /// `..n` over plain `Int`, where neither positions nor `Bounds` are wanted: it has no
    /// first value to start from.
    pub(super) fn no_first_value(&mut self, span: Span) -> TExpr {
        let code = cpl_diag::codes::TYPE_MISMATCH;
        let msg = "`..n` over `Int` has no first value: write `0..n`".to_string();
        let said = self.fail(span, Msg::verdict(code, msg));
        Self::error_said(span, said)
    }
}
