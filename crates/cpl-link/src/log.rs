//! Link's decisions as `log` events (plan/next/design/signals.md 4.2).
use crate::Linker;
use cpl_ir::ir::FuncKey;
use cpl_ir::prog::{CSet, CTy, InstKey};

impl Linker<'_> {
    /// A new instance: `link=debug@ITEM` shows its type arguments and what kind of fn it is.
    pub(crate) fn log_instance(&self, k: &InstKey) {
        let (name, kind) = match k.func {
            FuncKey::Decl(g) => (self.v.decls.fn_name(g), "decl"),
            FuncKey::Ctx(g, _) => (self.v.decls.fn_name(g), "ctx"),
            FuncKey::Lent(g, _) => (self.v.decls.fn_name(g), "lent"),
            FuncKey::Main => ("main", "main"),
            FuncKey::Case => ("case", "case"),
            FuncKey::Lambda(_) => ("", "lambda"),
            FuncKey::Const(_) => ("", "const"),
        };
        let log = self.v.bodies.log();
        let log = log.at(name);
        cpl_base::ev!(
            log,
            Link,
            Debug,
            "instance",
            targs = (k.targs.iter().map(CTy::to_ty).collect::<Option<Vec<_>>>())
                .map_or_else(|| "<error>".into(), |ts| self.v.decls.shown(&ts)),
            kind = kind,
            sets = sets_shown(&k.sets)
        );
    }
}

/// A key's closure sets, each its closures' fns: enough to tell two instances of one fn and
/// types apart.
fn sets_shown(sets: &[CSet]) -> String {
    let one = |s: &CSet| {
        let fns: Vec<String> = s.iter().map(|k| format!("{:?}", k.func)).collect();
        format!("{{{}}}", fns.join(","))
    };
    format!("[{}]", sets.iter().map(one).collect::<Vec<_>>().join(" "))
}
