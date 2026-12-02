//! Link's decisions as `log` events (plan/next/design/signals.md 4.2).
use crate::Link;
use cpl_next_ir::ir::FuncKey;
use cpl_next_ir::prog::{CTy, InstKey};

impl Link<'_> {
    /// A new instance: `link=debug@ITEM` shows its type arguments and what kind of fn it is.
    pub(crate) fn log_instance(&self, k: &InstKey) {
        let (name, kind) = match k.func {
            FuncKey::Decl(g) => (self.d.fn_name(g), "decl"),
            FuncKey::Ctx(g, _) => (self.d.fn_name(g), "ctx"),
            FuncKey::Lent(g, _) => (self.d.fn_name(g), "lent"),
            FuncKey::Main => ("main", "main"),
            FuncKey::Case => ("case", "case"),
            FuncKey::Lambda(_) => ("", "lambda"),
            FuncKey::Const(_) => ("", "const"),
        };
        let log = self.bodies.log();
        let log = log.at(name);
        cpl_next_base::ev!(
            log,
            Link,
            Debug,
            "instance",
            targs = self
                .d
                .shown(&k.targs.iter().map(CTy::to_ty).collect::<Vec<_>>()),
            kind = kind
        );
    }
}
