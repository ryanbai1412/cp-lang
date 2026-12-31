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

    /// A range literal where `Bounds<K>` (`want`) is wanted: its ends are `K`s, or else it is a
    /// `Range<K>` of positions, as `c.r..` of cuts, which std's `@coerce` fn converts. A literal
    /// that is neither is said as `Bounds<K>`'s.
    pub(super) fn bounds_literal(
        &mut self,
        ends: (Option<&next::Expr>, Option<&next::Expr>),
        inclusive: bool,
        (k, want): (Ty, Option<&Ty>),
        span: Span,
    ) -> TExpr {
        let (v, t) = self.trial(|cx| cx.bounds_value(ends, inclusive, k.clone(), span));
        let Some(want) = want.filter(|_| self.sink.said_since(t.mark.said)) else {
            self.commit(t);
            return v;
        };
        self.discard(t);
        let positions = self.range_ty(&k);
        let (r, t) = self.trial(|cx| {
            let r = cx.range_value(ends.0, ends.1, inclusive, None, positions.as_ref(), span);
            cx.coerce(r, want, Why::Checked)
        });
        if !self.sink.said_since(t.mark.said) {
            self.commit(t);
            return r;
        }
        self.discard(t);
        self.bounds_value(ends, inclusive, k, span)
    }

    /// `Range<K>`, the type std's `@role(range_literal)` fn builds over `K`.
    fn range_ty(&self, k: &Ty) -> Option<Ty> {
        let f = self.rows.role_fn(Role::RangeLiteral)?;
        let Ty::Struct(r, _, rest) = &self.items.f(f).ret else {
            return None;
        };
        Some(Ty::Struct(*r, vec![k.clone()], rest.clone()))
    }

    /// `lo..hi`, `lo..=hi`, `..hi`, `lo..` or `..` where `Bounds<K>` is wanted: each end given
    /// is a `K`, each one left out is `None`.
    fn bounds_value(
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
