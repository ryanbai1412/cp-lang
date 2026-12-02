//! The driver's query keys as an agent reads them (signals.md 1a).
use crate::consts::{RunKey, Within};
use crate::front::queries::Scope;
use crate::front::queries::{Declared, StdDeclared};
use crate::linked::BuildKey;
use cpl_next_base::ids::ItemNo;
use cpl_next_base::log::Val;
use cpl_next_base::show::{Names, Show, Shown};
use cpl_next_db::db::{Db, Namer};
use cpl_next_decls::paths::Paths;
use std::sync::Arc;

/// Names an item number by the declarations already computed, std's and each program's.
pub(crate) fn namer() -> Namer {
    Arc::new(|db: &Db, no: ItemNo| {
        let mut all = db.peek_all::<StdDeclared>();
        all.extend(db.peek_all::<Declared>());
        all.iter().find_map(|d| d.0.path(no))
    })
}

/// Item paths from one program's declarations.
pub(crate) struct ItemPaths<'a>(pub(crate) &'a dyn cpl_next_decls::views::Items);
impl Names for ItemPaths<'_> {
    fn item(&self, no: ItemNo) -> Option<String> {
        self.0.path(no)
    }
}

impl Show for Scope {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        match self {
            Scope::Program(f) => f.show(names, out),
            Scope::Std => out.field("scope", Val::Str("std")),
        }
    }
}

/// The root file, and each setting a run changes from the plain build.
impl Show for BuildKey {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.root.show(names, out);
        for (k, on) in [("events", self.events), ("bodies", self.bodies)] {
            if on {
                out.field(k, Val::Bool(true));
            }
        }
    }
}

impl Show for Within {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        if !self.running.is_empty() {
            let running: Vec<_> = self.running.iter().map(|k| k.0.clone()).collect();
            out.field("running", Val::Text(Shown::of(&running, names).text()));
        }
        if self.batch {
            out.field("batch", Val::Bool(true));
        }
    }
}

impl Show for RunKey {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.scope.show(names, out);
        self.within.show(names, out);
        out.field("tops", Val::Bool(self.tops));
        out.field("main", Val::Text(Shown::of(&self.main, names).text()));
        out.field("values", Val::Text(Shown::of(&self.values, names).text()));
    }
}
