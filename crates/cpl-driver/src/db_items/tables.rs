//! `decl_tables`: the tables a check reads by name, apart from the rest of `decls`, and
//! `table_read`, one read of them cut off by value (items.md I4c).

use super::DbItems;
use crate::linked::Scope;
use cpl_base::ids::ItemId;
use cpl_base::log::{Topic, Val};
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, DbError, Query, Shared};
use cpl_items::decls::{DeclTables, ModId};
use cpl_items::sym::Sym;
use cpl_items::views;
use cpl_ty::ty::{DomId, Ty};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// `decl_tables(scope)`: the names' texts, top-level domains and types, domains' names and
/// the modules seen, as `decls` declares them.
pub(crate) struct DeclTablesOf;
impl Query for DeclTablesOf {
    type Key = Scope;
    type Value = Shared<DeclTables>;
    const NAME: &'static str = "decl_tables";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let d = crate::front::queries::declared(db, scope)?;
        Ok(Shared(Arc::new(DeclTables::of(&d))))
    }
}

/// One lookup a check makes in its scope's [`DeclTables`].
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum TableAsk {
    /// Whether a name is declared, and its text: a name's id is its text's hash.
    Name(Sym),
    TopDom(Sym),
    TopDomName(DomId),
    FreshName(DomId),
    Seen(ModId),
    TopType(Sym),
}

impl Show for TableAsk {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        let (ask, at) = match self {
            TableAsk::Name(s) => ("name", format!("{s:?}")),
            TableAsk::TopDom(s) => ("top_dom", format!("{s:?}")),
            TableAsk::TopType(s) => ("top_type", format!("{s:?}")),
            TableAsk::TopDomName(c) => ("top_dom_name", c.nth.to_string()),
            TableAsk::FreshName(c) => ("fresh_name", c.nth.to_string()),
            TableAsk::Seen(m) => ("seen", m.0.to_string()),
        };
        out.field("ask", Val::Text(ask.to_string()));
        out.field("at", Val::Text(at));
    }
}

/// What one [`TableAsk`] finds.
#[derive(Clone, PartialEq)]
pub(crate) enum TablePart {
    Text(Option<String>),
    Dom(Option<Ty>),
    DomName(Option<Sym>),
    Fresh(Option<String>),
    Seen(bool),
    TopType(Option<(ItemId, Ty)>),
}
impl Eq for TablePart {}
impl Show for TablePart {
    fn show(&self, _: &dyn Names, _: &mut Shown) {}
}

/// `table_read((scope, ask))`: one lookup in `decl_tables(scope)`, cut off by value, so a body
/// depends only on the names and domains it reads.
pub(crate) struct TableRead;
impl Query for TableRead {
    type Key = (Scope, TableAsk);
    type Value = TablePart;
    const NAME: &'static str = "table_read";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, ask): &Self::Key) -> Result<TablePart, DbError> {
        let t = db.get::<DeclTablesOf>(scope)?.0;
        Ok(match ask {
            TableAsk::Name(s) => TablePart::Text(t.syms.find(*s).map(String::from)),
            TableAsk::TopDom(s) => TablePart::Dom(t.top_doms.get(s).cloned()),
            TableAsk::TopDomName(c) => TablePart::DomName(t.top_dom_names.get(c).copied()),
            TableAsk::FreshName(c) => TablePart::Fresh(t.fresh_name(c)),
            TableAsk::Seen(m) => TablePart::Seen(t.seen(*m)),
            TableAsk::TopType(s) => TablePart::TopType(t.top_type(*s)),
        })
    }
}

impl DbItems<'_> {
    /// The scope's tables, read uncounted: every lookup first records its [`TableAsk`].
    pub(super) fn tables(&self) -> &DeclTables {
        self.tables.get_or_init(|| {
            let got = self
                .db
                .get_covered::<DeclTablesOf>(&self.scope)
                .map(|s| s.0);
            crate::answered::answered_or(self.db, got, Arc::default())
        })
    }
    /// Records that the check made lookup `ask`, once per check, and gives the tables.
    pub(super) fn table(&self, ask: TableAsk) -> &DeclTables {
        let mut h = std::hash::DefaultHasher::new();
        ask.hash(&mut h);
        let key = h.finish();
        let recorded =
            |r: &BTreeMap<u64, Vec<TableAsk>>| r.get(&key).is_some_and(|v| v.contains(&ask));
        if !self.tables_read.lock().is_ok_and(|r| recorded(&r)) {
            let got = self.db.get::<TableRead>(&(self.scope.clone(), ask.clone()));
            crate::answered::answered_or(self.db, got.map(|_| ()), ());
            if let Ok(mut r) = self.tables_read.lock() {
                r.entry(key).or_default().push(ask);
            }
        }
        self.tables()
    }
}

impl cpl_items::sym::SymLookup for DbItems<'_> {
    fn get(&self, text: &str) -> Option<Sym> {
        self.table(TableAsk::Name(Sym::of(text))).syms.get(text)
    }
    fn text(&self, s: Sym) -> &str {
        self.table(TableAsk::Name(s)).syms.text(s)
    }
    fn find(&self, s: Sym) -> Option<&str> {
        self.table(TableAsk::Name(s)).syms.find(s)
    }
}

impl views::Texts for DbItems<'_> {
    fn text(&self, s: Sym) -> &str {
        self.table(TableAsk::Name(s)).syms.text(s)
    }
}

impl views::DomFacts for DbItems<'_> {
    fn top_dom(&self, name: Sym) -> Option<&Ty> {
        self.table(TableAsk::TopDom(name)).top_doms.get(&name)
    }
    fn top_dom_name(&self, c: &DomId) -> Option<Sym> {
        let t = self.table(TableAsk::TopDomName(c.clone()));
        t.top_dom_names.get(c).copied()
    }
    fn fresh_name(&self, c: &DomId) -> Option<String> {
        self.table(TableAsk::FreshName(c.clone())).fresh_name(c)
    }
    fn seen(&self, m: ModId) -> bool {
        self.table(TableAsk::Seen(m)).seen(m)
    }
}
