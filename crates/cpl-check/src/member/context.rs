//! Reading a context's field: `opt.k` (R09.1.2).
use cpl_ty::ty::Cause;

use super::*;
use super::{bare_name, Called};

impl Infer<'_> {
    /// `opt.k`: what the innermost `with` around it set, else the field's default (R09.1.2).
    pub(super) fn ctx_read(
        &mut self,
        base: &next::Expr,
        name: Called<'_>,
        span: Span,
    ) -> Option<TExpr> {
        let Some(n) = &bare_name(base) else {
            return None;
        };
        let Some(decls::Named::Context(id)) = (self.lookup(n).is_none())
            .then(|| self.named(self.b.module, n))
            .flatten()
        else {
            return None;
        };
        let c = self.items.context(id);
        let Some(f) = c
            .fields
            .iter()
            .find(|f| self.syms.get(name.text) == Some(f.name))
        else {
            let code = cpl_diag::codes::UNKNOWN_FIELD;
            self.err(
                span,
                Msg::verdict(code, format!("context `{n}` has no field `{}`", name.text)),
            );
            return Some(TExpr {
                kind: TK::Error,
                ty: Ty::Error(Cause::Pending),
                span,
            });
        };
        let set = (self.b.frames.iter().rev()).find(|x| x.ctx == id && x.field == name.text);
        let (value, m) = match set {
            Some(x) => (x.value.clone(), self.b.module),
            None => (f.default.clone()?, c.module),
        };
        let m = std::mem::replace(&mut self.b.module, m);
        let ty = match &f.ty {
            // The type is written in the context's declaration, not here: reading it names nothing
            // in this item.
            decls::TyForm::Written(t) => self.unrecorded(|cx| cx.body_ty(t, &mut Vec::new())),
            decls::TyForm::Param(_)
            | decls::TyForm::SelfTy
            | decls::TyForm::SelfAssoc(_)
            | decls::TyForm::Named(..)
            | decls::TyForm::Record(_) => {
                let msg = format!("context `{n}`'s field `{}` has no written type", name.text);
                self.err(span, Msg::internal(msg));
                Ty::Error(Cause::Pending)
            }
        };
        let v = self.expr(&value, Some(&ty));
        self.b.module = m;
        Some(self.coerce(v, &ty))
    }
}
