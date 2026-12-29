//! A `with` line's contexts: the frames each sets, and the context and fields it names (R09.1).
use super::*;

impl Infer<'_> {
    /// `with ctx(f: v, ..)`: the fields it sets, each to a constant (R09.1.2); `None` when `ctx`
    /// names no context.
    pub(super) fn ctx_frames(
        &mut self,
        ctx: &str,
        head: Option<&next::Expr>,
        args: &[next::Arg],
    ) -> Option<Vec<super::CtxFrame>> {
        let Some(decls::Named::Context(id)) = self.named(self.b.module, ctx) else {
            return None;
        };
        if let Some(h) = head {
            self.resolve(Self::first_tok(h), Resolution::Context(id));
        }
        let c = self.items.context(id);
        let mut fs = Vec::new();
        for a in args {
            let Some(value) = a.value() else {
                continue;
            };
            let at = self.at(&value);
            let field = a.label().map(|n| n.text().to_string()).unwrap_or_default();
            let index = c
                .fields
                .iter()
                .position(|x| self.syms.text(x.name) == field);
            if let (Some(index), Some(label)) = (index, a.label()) {
                self.resolve(Self::tok(&label), Resolution::CtxField { ctx: id, index });
            }
            if index.is_none() {
                let code = cpl_diag::codes::UNKNOWN_ARG_NAME;
                let msg =
                    Msg::verdict(code, format!("context `{}` has no field `{field}`", c.name));
                self.err(at, msg);
            } else if self.const_value(&value).is_none() {
                let code = cpl_diag::codes::CONTEXT_NOT_CONSTANT;
                let msg = Msg::verdict(code, format!("`{}.{field}` is set to a constant", c.name));
                self.err(at, msg);
            } else {
                fs.push(super::CtxFrame {
                    ctx: id,
                    field,
                    value,
                    item: self.b.item.clone(),
                    module: self.b.module,
                });
            }
        }
        Some(fs)
    }
}
