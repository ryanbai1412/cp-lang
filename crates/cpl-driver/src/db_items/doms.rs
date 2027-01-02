//! `decl_doms`: the domains a check that does not read by key declares before it starts, apart
//! from `decl_basics`, so a new domain checks no body that reads by key (items.md I4c).

use super::DbItems;
use crate::linked::Scope;
use cpl_base::log::Topic;
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, Db, DbError, Query, Shared};
use std::sync::Arc;

/// The domains decls declares, and the `domain C`s fns' results bind with their names: what a
/// check that does not read by key declares before it starts (`top_checker`).
#[derive(Clone, Default, PartialEq)]
pub(crate) struct DomKeysOf {
    pub(super) dom_keys: Vec<cpl_ty::ty::DomId>,
    pub(super) fresh_doms: Vec<(cpl_ty::ty::DomId, String)>,
}

impl Show for DomKeysOf {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("dom_keys", self.dom_keys.len());
        out.count("fresh_doms", self.fresh_doms.len());
    }
}

/// `decl_doms(scope)`: `decls`' [`DomKeysOf`], cut off by value. A body that reads by key
/// reads none of it, so a new domain checks no other body.
pub(crate) struct DomKeys;
impl Query for DomKeys {
    type Key = Scope;
    type Value = Shared<DomKeysOf>;
    const NAME: &'static str = "decl_doms";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let d = crate::front::queries::declared(db, scope)?;
        Ok(Shared(Arc::new(DomKeysOf {
            dom_keys: d.dom_keys.clone(),
            fresh_doms: d.fresh_doms.clone(),
        })))
    }
}

/// Only the program's top-level check allocates slots for every global and domain.
/// Individual bodies load the globals and domains they actually use.
pub(crate) fn top_checker<'a>(
    db: &Db,
    scope: &Scope,
    cx: crate::CheckCx<'a, DbItems<'_>>,
    build: crate::Build,
) -> Result<cpl_check::Checker<'a>, DbError> {
    let slots = db.get::<super::tops::TopValues>(scope)?.0;
    let doms = db.get::<DomKeys>(scope)?.0;
    let mut c = cpl_check::Checker::new(&cx, build, &slots.values);
    for k in &doms.dom_keys {
        c.declared_dom(k.clone());
    }
    for (i, name) in &doms.fresh_doms {
        c.fresh_dom(i.clone(), name);
    }
    Ok(c)
}
