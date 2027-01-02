//! Bind a checked expression once, at the point where it must run.

use super::*;

impl TExpr {
    /// A call and the argument setup wrapped around it by `expr::block`
    /// share a span. A source block has its own scope and span.
    pub(super) fn after_setup(&self) -> &Self {
        if let TK::Block(_, Some(tail)) = &self.kind {
            if tail.span == self.span {
                return tail;
            }
        }
        self
    }

    /// Bind this operand at its evaluation point and leave a read in its place.
    fn bind_to(&mut self, var: VarRef) -> TStmt {
        let read = Self {
            kind: TK::Var(var),
            ty: self.ty.clone(),
            span: self.span,
        };
        TStmt::Let(var, std::mem::replace(self, read))
    }

    /// Take a snapshot before a later write can change the source (R01.6.4).
    pub(super) fn owned(self) -> Self {
        Self {
            ty: self.ty.clone(),
            span: self.span,
            kind: TK::Owned(Box::new(self)),
        }
    }
}

impl Infer<'_> {
    /// Save a name left in place by hoist before a later operand can
    /// overwrite it. A store consumes its RHS here, like a source `let`.
    /// A temporary would delay the move until after calls in the index.
    pub(super) fn save_name(
        &mut self,
        value: &mut TExpr,
        role: &str,
        consume: bool,
        out: &mut Vec<TStmt>,
    ) {
        let TK::Var(v) = value.kind else { return };
        if self.row(v).fixed || self.row(v).temp {
            return;
        }
        let saved = self.synthetic(role, value.ty.clone(), !consume);
        out.push(value.bind_to(saved));
    }

    /// A binding the checker makes for its own use: no suggestion or fix names it.
    pub(super) fn temp(&mut self, role: &str, ty: Ty) -> VarRef {
        self.synthetic(role, ty, true)
    }

    fn synthetic(&mut self, role: &str, ty: Ty, temp: bool) -> VarRef {
        let v = self.bind(role, ty);
        if let Some(row) = self.row_mut(v) {
            (row.synthetic, row.temp) = (true, temp);
        }
        v
    }

    /// Replace an operand with its read. The caller places the binding
    /// before the arguments, in a conditional branch, or at the current point.
    pub(super) fn hold_in_place(&mut self, name: &str, operand: &mut TExpr) -> TStmt {
        let var = self.temp(name, operand.ty.clone());
        operand.bind_to(var)
    }

    /// Some callers also record the binding itself, e.g. in a capture list.
    pub(super) fn hold_var(
        &mut self,
        name: &str,
        value: TExpr,
        ty: Ty,
        out: &mut Vec<TStmt>,
    ) -> VarRef {
        let var = self.temp(name, ty);
        out.push(TStmt::Let(var, value));
        var
    }

    /// A checked read may have a more specific type than the initializer.
    /// Keep its source location separate from the initializer's.
    pub(super) fn hold_as(
        &mut self,
        name: &str,
        value: TExpr,
        ty: Ty,
        span: Span,
        out: &mut Vec<TStmt>,
    ) -> TExpr {
        let var = self.hold_var(name, value, ty.clone(), out);
        TExpr {
            kind: TK::Var(var),
            ty,
            span,
        }
    }

    pub(super) fn hold_at(
        &mut self,
        name: &str,
        value: TExpr,
        span: Span,
        out: &mut Vec<TStmt>,
    ) -> TExpr {
        let ty = value.ty.clone();
        self.hold_as(name, value, ty, span, out)
    }

    /// Number successive holds of the same role within an evaluation sequence.
    pub(super) fn hold(&mut self, v: TExpr, what: &str, out: &mut Vec<TStmt>) -> TExpr {
        let span = v.span;
        self.hold_at(&format!("{what}{}", out.len()), v, span, out)
    }

    pub(super) fn hold_owned(&mut self, v: TExpr, what: &str, out: &mut Vec<TStmt>) -> TExpr {
        self.hold(v.owned(), what, out)
    }

    /// Reuse a plain field path. Evaluate indices, calls and checks just once.
    pub(super) fn held(&mut self, v: TExpr) -> (Vec<TStmt>, TExpr) {
        if matches!(v.field_root().kind, TK::Var(_)) {
            return (Vec::new(), v);
        }
        let mut pre = Vec::new();
        let span = v.span;
        let read = self.hold_at("$opt", v, span, &mut pre);
        (pre, read)
    }
}
