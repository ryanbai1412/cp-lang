//! Bind a checked expression once, at the point where it must run.

use super::*;

/// A binding whose evaluation point is chosen by the enclosing construct.
/// In particular, each `?` belongs inside the success arm of the previous one.
pub(super) struct Held {
    var: VarRef,
    value: TExpr,
}

impl Held {
    pub(super) fn read(&self, span: Span) -> TExpr {
        TExpr {
            kind: TK::Var(self.var),
            ty: self.value.ty.clone(),
            span,
        }
    }

    pub(super) fn statement(self) -> TStmt {
        TStmt::Let(self.var, self.value)
    }
}

impl TExpr {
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
    /// A binding the checker makes for its own use: no suggestion or fix names it.
    pub(super) fn temp(&mut self, role: &str, ty: Ty) -> VarRef {
        let v = self.bind(role, ty);
        if let Some(row) = self.row_mut(v) {
            (row.synthetic, row.temp) = (true, true);
        }
        v
    }

    /// Replace an operand with its read. The caller places the binding
    /// before the arguments, in a conditional branch, or at the current point.
    pub(super) fn hold_in_place(&mut self, name: &str, operand: &mut TExpr) -> Held {
        let var = self.temp(name, operand.ty.clone());
        let read = TExpr {
            kind: TK::Var(var),
            ty: operand.ty.clone(),
            span: operand.span,
        };
        Held {
            var,
            value: std::mem::replace(operand, read),
        }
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
        out.push(Held { var, value }.statement());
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
