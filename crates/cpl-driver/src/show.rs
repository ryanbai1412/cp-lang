//! The driver's query keys as an agent reads them (signals.md 1a).
use crate::consts::{RunKey, Within};
use crate::front::queries::Scope;
use crate::front::queries::{Declared, StdDeclared};
use crate::linked::BuildKey;
use cpl_base::ids::ItemNo;
use cpl_base::log::Val;
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Db, Namer};
use cpl_items::paths::Paths;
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
pub(crate) use cpl_items::paths::ItemPaths;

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
        if let Some(n) = self.opt_limit {
            out.field("opt_limit", Val::Int(n as i64));
        }
        if self.roots == cpl_base::build::RootSet::Callable {
            out.field("callable", Val::Bool(true));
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

/// The driver's answers by their parts: the parse and the program itself are shown by `dump`.
impl Show for crate::front::items::Parsed {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("diagnostics", self.diagnostics.len());
    }
}
impl Show for crate::front::StdForms {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.0.show(names, out);
    }
}
impl Show for crate::front::StdUses {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.0.show(names, out);
    }
}
impl Show for crate::front::Manifest {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("modules", self.names.len());
        if let Some(core) = self.core {
            out.field("core", Val::Text(self.names[core].clone()));
        }
        out.count("prelude", self.prelude.len());
    }
}
impl Show for crate::front::items::FileNodes {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        out.seq("items", self.ids(), names);
    }
}
impl Show for crate::front::items::Item {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("hash", Val::Text(format!("{:016x}", self.hash)));
    }
}
/// Whether it built: its instances, or the diagnostics that stopped it.
impl Show for crate::linked::Built {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        match &self.0 {
            Ok(_) => out.field("ok", Val::Bool(true)),
            Err(ds) => {
                out.field("ok", Val::Bool(false));
                let texts: Vec<String> = ds.iter().map(|d| d.to_string()).collect();
                out.field("diags", Val::Text(format!("[{}]", texts.join(" | "))));
            }
        }
    }
}
/// Whether the stage ran clean: or the diagnostics that stopped it.
impl<T> Show for crate::linked::Staged<T> {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        match &self.0 {
            Ok(_) => out.field("ok", Val::Bool(true)),
            Err(ds) => {
                out.field("ok", Val::Bool(false));
                let texts: Vec<String> = ds.iter().map(|d| d.to_string()).collect();
                out.field("diags", Val::Text(format!("[{}]", texts.join(" | "))));
            }
        }
    }
}
impl Show for crate::linked::OwnErrors {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        out.seq("errors", self.errors.values().flatten(), names);
    }
}

/// How a type names what only the program's source says, as the user wrote it: a body's domain by
/// its name or ends, a constant argument by its text. Hover and the check harness both read
/// types this way, so no place key reaches either (check.md S21).
pub(crate) struct AsWritten<'a> {
    pub loaded: &'a cpl_items::modules::Loaded,
    /// The structs a type names, for their sugar and bare names.
    pub items: &'a dyn cpl_items::views::Signatures,
    /// What a user calls each domain the program declares: its name or its ends.
    pub domains: &'a std::collections::BTreeMap<cpl_ty::ty::DomId, String>,
}

/// [`AsWritten`] inside a declaration, its type parameters by their names.
pub(crate) struct InDecl<'a> {
    pub written: AsWritten<'a>,
    pub generics: &'a [String],
}

impl cpl_ty::show::Written for InDecl<'_> {
    fn domain(&self, d: &cpl_ty::ty::DomId) -> String {
        self.written.domain(d)
    }
    fn constant(&self, at: &cpl_base::ids::SourceId) -> String {
        self.written.constant(at)
    }
    fn structure(
        &self,
        d: cpl_ty::ty::StructId,
        ts: &[cpl_ty::ty::Ty],
        show: &dyn Fn(&cpl_ty::ty::Ty) -> String,
    ) -> Option<String> {
        self.written.structure(d, ts, show)
    }
    fn param(&self, i: usize) -> String {
        self.generics
            .get(i)
            .cloned()
            .unwrap_or_else(|| format!("T{i}"))
    }
}

impl cpl_ty::show::Written for AsWritten<'_> {
    fn domain(&self, d: &cpl_ty::ty::DomId) -> String {
        match self.domains.get(d) {
            Some(shown) => shown.clone(),
            None if !d.item.name.is_empty() => d.item.name.to_string(),
            None => "a range".into(),
        }
    }

    fn constant(&self, at: &cpl_base::ids::SourceId) -> String {
        let text = self.loaded.text_of(at);
        let span = text.span(at);
        let written = text.text.get(span.start as usize..span.end as usize);
        written.map_or_else(|| "a constant".into(), |w| w.trim().to_string())
    }

    /// As a diagnostic writes it: the option, array and tuple structs by their sugar, a record by
    /// its fields, any other by its bare name.
    fn structure(
        &self,
        d: cpl_ty::ty::StructId,
        ts: &[cpl_ty::ty::Ty],
        show: &dyn Fn(&cpl_ty::ty::Ty) -> String,
    ) -> Option<String> {
        use cpl_items::decls::Role;
        let list = |ts: &[cpl_ty::ty::Ty]| ts.iter().map(show).collect::<Vec<_>>().join(", ");
        let tuple = |s| self.items.tuple(self.items.s(s).fields.len()) == Some(s);
        let s = self.items.s(d);
        match ts {
            [t] if Some(d) == self.items.role_struct(Role::Option) => {
                return Some(format!("?{}", show(t)));
            }
            [k, t] if Some(d) == self.items.role_struct(Role::Array) => {
                let at = match k {
                    cpl_ty::ty::Ty::Range(0, hi) if *hi < i64::MAX => (hi + 1).to_string(),
                    cpl_ty::ty::Ty::Struct(k, ks, _) if tuple(*k) => list(ks),
                    k => show(k),
                };
                return Some(format!("[{at}]{}", show(t)));
            }
            [..] => {}
        }
        if ts.len() > 1 && tuple(d) {
            return Some(format!("({})", list(ts)));
        }
        if s.record {
            let fields = s.fields.iter().zip(ts);
            let fs: Vec<String> = (fields)
                .map(|((f, _), t)| format!("{}: {}", self.items.text(*f), show(t)))
                .collect();
            return Some(format!("({})", fs.join(", ")));
        }
        if s.name.is_empty() {
            return None;
        }
        Some(match ts.is_empty() {
            true => s.name.clone(),
            false => format!("{}<{}>", s.name, list(ts)),
        })
    }
}
