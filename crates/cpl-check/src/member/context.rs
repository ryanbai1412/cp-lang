//! Reading a context's field: `opt.k` (R09.1.2).

use super::*;
use super::{bare_name, Called};
use cpl_items::syntax_ref::{ast_at, ast_of};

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
        let at = (c.fields.iter()).position(|f| self.syms.get(name.text) == Some(f.name));
        let Some((k, f)) = at.map(|k| (k, &c.fields[k])) else {
            let code = cpl_diag::codes::UNKNOWN_FIELD;
            let said = self.fail(
                span,
                Msg::verdict(code, format!("context `{n}` has no field `{}`", name.text)),
            );
            return Some(TExpr {
                kind: TK::Error,
                ty: Ty::Error(said),
                span,
            });
        };
        let set = (self.b.env.frames.iter().rev()).find(|x| x.ctx == id && x.field == name.text);
        let (value, m, item) = match set {
            Some(x) => (x.value.clone(), x.module, x.item.clone()),
            None => (
                ast_at(self.bodies, f.default.as_ref()?)?,
                c.module,
                c.item.clone(),
            ),
        };
        let mine = std::mem::replace(&mut self.b.module, c.module);
        let ty = match ast_of::<cpl_syntax::ast::Type>(self.bodies, f.ty.as_ref()) {
            // The type is written in the context's declaration, not here: reading it names nothing
            // in this item.
            Some(t) => self.unrecorded(|cx| cx.body_ty(&t, &mut Vec::new())),
            None => {
                let msg = format!("context `{n}`'s field `{}` has no written type", name.text);
                let said = self.fail(span, Msg::internal(msg));
                Ty::Error(said)
            }
        };
        self.b.module = mine;
        let want = Want::new(&ty, Why::Ctx(id, k));
        Some(self.default_arg((&value, m, item), &[], want, span))
    }
}
