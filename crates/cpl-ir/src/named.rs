//! IR keys as an agent reads them in a log or query field (signals.md 1a).
use crate::ir::FuncKey;
use cpl_base::log::Val;
use cpl_base::show::{Names, Show, Shown};

/// The fn by path, and which copy or what kind of body it is when not a plain decl.
impl Show for FuncKey {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        match self {
            FuncKey::Main => out.item("main".into()),
            FuncKey::Case => out.item("case".into()),
            FuncKey::Decl(f) => f.show(names, out),
            FuncKey::Ctx(f, k) => {
                f.show(names, out);
                out.field("ctx", Val::from(*k));
            }
            FuncKey::Lent(f, k) => {
                f.show(names, out);
                out.field("lent", Val::from(*k));
            }
            FuncKey::Lambda(l) => l.show(names, out),
            FuncKey::Const(c) => {
                c.show(names, out);
                out.field("kind", Val::Str("const"));
            }
        }
    }
}

/// The instance by its fn, then how many type arguments and sets it has.
impl Show for crate::prog::InstKey {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.func.show(names, out);
        out.count("targs", self.targs.len());
        out.count("sets", self.sets.len());
    }
}
