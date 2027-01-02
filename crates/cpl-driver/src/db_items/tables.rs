//! `decl_tables`: the tables a check reads by name, apart from the rest of `decls`, and
//! `table_read`, one read of them cut off by value (items.md I4c).

use super::read::{got, optional, Got};
use super::DbItems;
use crate::front::answers::{RolesOf, StructClaimsOf};
use crate::linked::Scope;
use cpl_base::log::{Topic, Val};
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, DbError, Query, Shared};
use cpl_items::decls::{DeclTables, ModId, Role};
use cpl_items::sym::Sym;
use cpl_items::views;
use cpl_ty::ty::{DomId, TraitId, Ty};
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

/// One lookup in the scope's names, roles or struct claims.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum TableAsk {
    /// Whether a name is declared, and its text: a name's id is its text's hash.
    Name(Sym),
    RecordHome,
    TopDom(Sym),
    TopDomName(DomId),
    FreshName(DomId),
    Seen(ModId),
    TopType(Sym),
    RoleStruct(Role),
    RoleTrait(Role),
    RoleFn(Role),
    Tuple(usize),
    Member(Sym),
    DomainTrait,
    OperatorFns(Sym),
    OperatorTraits(Sym),
    LiteralTrait(Sym),
    OperatorOf(TraitId),
}

impl Show for TableAsk {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        let (ask, at) = match self {
            TableAsk::RecordHome => ("record_home", String::new()),
            TableAsk::Name(s) => ("name", format!("{s:?}")),
            TableAsk::TopDom(s) => ("top_dom", format!("{s:?}")),
            TableAsk::TopType(s) => ("top_type", format!("{s:?}")),
            TableAsk::TopDomName(c) => ("top_dom_name", c.nth.to_string()),
            TableAsk::FreshName(c) => ("fresh_name", c.nth.to_string()),
            TableAsk::Seen(m) => ("seen", m.0.to_string()),
            TableAsk::RoleStruct(r) => ("role_struct", format!("{r:?}")),
            TableAsk::RoleTrait(r) => ("role_trait", format!("{r:?}")),
            TableAsk::RoleFn(r) => ("role_fn", format!("{r:?}")),
            TableAsk::Tuple(n) => ("tuple", n.to_string()),
            TableAsk::Member(m) => ("member", format!("{m:?}")),
            TableAsk::DomainTrait => ("domain_trait", String::new()),
            TableAsk::OperatorFns(op) => ("operator_fns", format!("{op:?}")),
            TableAsk::OperatorTraits(op) => ("operator_traits", format!("{op:?}")),
            TableAsk::LiteralTrait(op) => ("literal_trait", format!("{op:?}")),
            TableAsk::OperatorOf(tr) => ("operator_of", cpl_base::show::item_path(tr.0, names)),
        };
        out.field("ask", Val::Text(ask.to_string()));
        out.field("at", Val::Text(at));
    }
}

/// `table_read((scope, ask))`: one table lookup, cut off by value, so a body
/// depends only on the names, domains and roles it reads.
pub(crate) struct TableRead;
impl Query for TableRead {
    type Key = (Scope, TableAsk);
    type Value = Got;
    const NAME: &'static str = "table_read";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, ask): &Self::Key) -> Result<Got, DbError> {
        let tables = || db.get::<DeclTablesOf>(scope).map(|t| t.0);
        let roles = || db.get::<RolesOf>(scope).map(|t| t.0);
        let claims = || db.get::<StructClaimsOf>(scope).map(|t| t.0);
        Ok(match ask {
            TableAsk::RecordHome => {
                let lib = db.get::<crate::front::StdLibAnswers>(&())?.0;
                let facts = &lib.facts;
                optional(facts.record_home.clone().map(|home| (home, facts.salt)))
            }
            TableAsk::Name(s) => optional(tables()?.syms.find(*s).map(String::from)),
            TableAsk::TopDom(s) => optional(tables()?.top_doms.get(s).cloned()),
            TableAsk::TopDomName(c) => optional(tables()?.top_dom_names.get(c).copied()),
            TableAsk::FreshName(c) => optional(tables()?.fresh_name(c)),
            TableAsk::Seen(m) => got(tables()?.seen(*m)),
            TableAsk::TopType(s) => optional(tables()?.top_type(*s)),
            TableAsk::RoleStruct(r) => optional(claims()?.role(*r)),
            TableAsk::RoleTrait(r) => optional(roles()?.roles.trait_of(*r)),
            TableAsk::RoleFn(r) => optional(roles()?.role_fn(*r)),
            TableAsk::Tuple(n) => optional(claims()?.tuples.get(n).copied()),
            TableAsk::Member(m) => optional(claims()?.member(*m)),
            TableAsk::DomainTrait => optional(roles()?.roles.domain),
            TableAsk::OperatorFns(op) => got(roles()?
                .op_fns
                .iter()
                .filter(|(o, _)| o == op)
                .copied()
                .collect::<Vec<_>>()),
            TableAsk::OperatorTraits(op) => got(roles()?
                .operators
                .iter()
                .filter(|(o, _)| o == op)
                .map(|(_, t)| *t)
                .collect::<Vec<_>>()),
            TableAsk::LiteralTrait(op) => optional(
                roles()?
                    .literals
                    .iter()
                    .find(|(o, _)| o == op)
                    .map(|(_, t)| *t),
            ),
            TableAsk::OperatorOf(tr) => optional(
                roles()?
                    .operators
                    .iter()
                    .find(|(_, t)| t == tr)
                    .map(|(o, _)| *o),
            ),
        })
    }
}

impl DbItems<'_> {
    pub(super) fn table<T: 'static>(&self, ask: TableAsk) -> Option<&T> {
        self.cached::<TableRead, _>(&self.tables, ask)
            .and_then(Got::live)
    }
}

impl cpl_items::sym::SymLookup for DbItems<'_> {
    fn get(&self, text: &str) -> Option<Sym> {
        let s = Sym::of(text);
        self.find(s)
            .map(|had| cpl_items::sym::collided(had, text, s))
    }
    fn text(&self, s: Sym) -> &str {
        self.find(s).expect("missing declared symbol")
    }
    fn find(&self, s: Sym) -> Option<&str> {
        self.table(TableAsk::Name(s)).map(String::as_str)
    }
}

impl views::Texts for DbItems<'_> {
    fn text(&self, s: Sym) -> &str {
        cpl_items::sym::SymLookup::text(self, s)
    }
}

impl views::DomFacts for DbItems<'_> {
    fn top_dom(&self, name: Sym) -> Option<&Ty> {
        self.table(TableAsk::TopDom(name))
    }
    fn top_dom_name(&self, c: &DomId) -> Option<Sym> {
        self.table(TableAsk::TopDomName(c.clone())).copied()
    }
    fn fresh_name(&self, c: &DomId) -> Option<String> {
        self.table(TableAsk::FreshName(c.clone())).cloned()
    }
    fn seen(&self, m: ModId) -> bool {
        self.table(TableAsk::Seen(m)).copied().unwrap_or_default()
    }
}
