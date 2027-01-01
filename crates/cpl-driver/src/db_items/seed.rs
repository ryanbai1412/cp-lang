//! `decl_seed`: what of `decls` the top level's check seeds, apart from the rest of `decls`, so
//! an edit that keeps it reruns no top-level check by it (items.md I6).

use crate::linked::{DbKeyed, Scope};
use cpl_base::log::Topic;
use cpl_db::db::{Computing, DbError, Query, Shared};
use cpl_items::seed::Seed;
use std::sync::Arc;

/// `decl_seed(scope, build)`: the top level's seeds, cut off by value.
pub(crate) struct DeclSeed;
impl Query for DeclSeed {
    type Key = (Scope, crate::Build);
    type Value = Shared<Seed>;
    const NAME: &'static str = "decl_seed";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, build): &Self::Key) -> Result<Self::Value, DbError> {
        let d = crate::front::queries::declared(db, scope)?;
        let keyed = DbKeyed::alone(db, scope.clone(), build);
        Ok(Shared(Arc::new(d.seed(&keyed.values()))))
    }
}

/// Check `c` seeded with `s` and the top-level items `top`, in order.
pub(crate) fn seeded<'a>(
    mut c: crate::check::Checker<'a>,
    s: &Seed,
    top: &[cpl_base::ids::ItemId],
) -> crate::check::Checker<'a> {
    for (at, code, msg) in &s.misdeclared {
        c.misdeclared(at.clone(), *code, msg.clone());
    }
    for (at, msg) in &s.clashes {
        c.misdeclared(
            at.clone(),
            cpl_diag::codes::DUPLICATE_DEFINITION,
            msg.clone(),
        );
    }
    for (id, at) in &s.test_fns {
        c.test_fn(*id, at.clone());
    }
    for (id, at) in &s.interactor_fns {
        c.interactor_fn(*id, at.clone());
    }
    for (id, at) in &s.checker_fns {
        c.checker_fn(*id, at.clone());
    }
    for id in top {
        c.top(id.clone());
    }
    for &(st, seen) in &s.structs {
        if seen {
            c.sized(st);
        }
        c.fields(st);
    }
    c
}
