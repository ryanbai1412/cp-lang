//! Patterns over an optional itself: `Some(p)`, matched through std's `@pattern` fn (R06.4).

use super::*;

impl Infer<'_> {
    /// `pat` against `read`, or, given the `inner` type of an optional `read`, against its value
    /// once its flag holds: `let`'s unwrapping (R02.4.2).
    pub(crate) fn refute_in(
        &mut self,
        pat: &next::Pattern,
        read: TExpr,
        inner: Option<Ty>,
        mutable: bool,
        binds: &mut Vec<TStmt>,
    ) -> Option<TExpr> {
        let Some(inner) = inner else {
            return self.refute(pat, &read, mutable, binds);
        };
        let span = read.span;
        let flag = TExpr {
            kind: TK::Field(Box::new(read.clone()), 0),
            ty: Ty::Bool,
            span,
        };
        let val = TExpr {
            kind: TK::Field(Box::new(read), 1),
            ty: inner,
            span,
        };
        let rest = self.refute(pat, &val, mutable, binds);
        Self::both(Some(flag), rest)
    }
    /// The name of the `@pattern` fn a pattern over `?T` calls: std's `Some`, as declared.
    pub(crate) fn present_name(&self) -> String {
        let opt = self
            .role_structs
            .role_struct(cpl_items::decls::Role::Option);
        present_ctor(self.marks, self.items, opt)
            .unwrap_or_default()
            .to_string()
    }
    /// Whether `head`, where the body is, names an `@pattern` fn: `Some`.
    pub(super) fn present_pattern(&self, head: &str) -> bool {
        (self.fn_named(self.b.module, head))
            .is_some_and(|f| self.rows.marked(f, Decorator::Pattern))
    }
    /// `Some(p)` against the optional `v`: its flag, and `p` against its value.
    pub(super) fn refute_present(
        &mut self,
        head: &str,
        args: &[next::Pattern],
        span: Span,
        v: &TExpr,
        mutable: bool,
        binds: &mut Vec<TStmt>,
    ) -> Option<TExpr> {
        let mk = |kind, ty| TExpr { kind, ty, span };
        let Some(inner) = self.optional_of(&v.ty) else {
            self.mismatch(span, &format!("`{head}(..)`"), &v.ty);
            return None;
        };
        let [p] = args else {
            let code = cpl_diag::codes::WRONG_ARG_COUNT;
            self.err(
                span,
                Msg::verdict(
                    code,
                    format!("`{head}(..)` takes 1 pattern, found {}", args.len()),
                ),
            );
            return None;
        };
        let flag = mk(TK::Field(Box::new(v.clone()), 0), Ty::Bool);
        let val = mk(TK::Field(Box::new(v.clone()), 1), inner);
        let rest = self.refute(p, &val, mutable, binds);
        Self::both(Some(flag), rest)
    }
}

/// The `@pattern` fn whose result is the optional struct `opt` (R06.4): the fn `Some(p)`
/// matches through, found by its mark, not its name.
fn present_ctor<'a>(
    marks: &dyn views::MarkSearches,
    items: &'a dyn Items,
    opt: Option<StructId>,
) -> Option<&'a str> {
    Some(items.f(marks.pattern_of(opt?)?).name.as_str())
}
