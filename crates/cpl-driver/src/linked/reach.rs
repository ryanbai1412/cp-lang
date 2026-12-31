//! What a caller's checks can change in a `uses checks` fn, and the copy keys it masks.

use super::*;
use crate::Reached;
use cpl_ir::ir;

/// `check_reach(scope, build, tops, f)`: the checks a caller's setting can change in `uses
/// checks` fn `f` (R09.1.3): those its own lowered code asks about, and each `uses checks` fn's
/// it calls, a trait's fn's by every fn it can run. A cycle settles as the least fixpoint from
/// none.
pub struct CheckReach;
impl Query for CheckReach {
    type Key = (Scope, Build, bool, cpl_ty::ty::FnId);
    type Value = Checks;
    const NAME: &'static str = "check_reach";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let d = crate::db_items::DbItems::new(db, &key.0);
        if !d.declares(key.3) {
            return Ok(Checks::NONE);
        }
        let mut calls = crate::check::run_by(&d, key.3);
        let mut reach = Checks::NONE;
        // Its body's answers are std's own for a std fn; what runs it stays this scope's.
        let own = fn_key(db, &key.0, &key.1.typing(), key.2, key.3);
        if let Some(l) = db.get::<Lowered>(&own)? {
            reach = l.0.reaches;
        }
        if let Some(a) = db.get::<Body>(&(own.0.clone(), own.1.typing(), own.2, own.3))? {
            calls.extend(a.0.typed.calls.iter().map(|c| c.1));
        }
        for g in calls
            .into_iter()
            .filter(|&g| crate::check::uses_checks(&d, g))
        {
            let k = (key.0.clone(), key.1.clone(), key.2, g);
            reach = reach.join(db.get::<CheckReach>(&k)?);
        }
        Ok(reach)
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(Checks::NONE)
    }
}

impl DbKeyed<'_> {
    /// The checks a caller's setting can change in `uses checks` fn `f` (`check_reach`): all of
    /// them where that has no answer.
    pub(crate) fn check_reach(&self, build: &Build, f: cpl_ty::ty::FnId) -> Checks {
        let key = (self.scope.clone(), build.clone(), self.tops, f);
        answered_or(self.db, self.db.get::<CheckReach>(&key), Checks::CHECKED)
    }
}

impl Reached<'_> {
    /// The key context copy `k` runs as (`Reachable::masked`).
    pub(crate) fn mask(&self, k: &ir::FuncKey) -> ir::FuncKey {
        let ir::FuncKey::Ctx(g, c) = k else {
            return k.clone();
        };
        let Some(ask) = self.copy_ask(*g, *c).filter(|a| a.checks().is_some()) else {
            return k.clone();
        };
        let reaches = self.keyed.check_reach(&self.build, *g);
        match ask.masked(self.items, self.build.checks, reaches) {
            None => ir::FuncKey::Decl(*g),
            Some(a) => {
                self.ask(std::slice::from_ref(&a));
                let (g, c) = a.copy();
                ir::FuncKey::Ctx(g, c)
            }
        }
    }
}

/// What a build's link reaches bodies from: a program's top level under a build, or a
/// constant's run.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum LinkCtx {
    Program(FileId, Build),
    Run(crate::consts::RunKey),
}
impl cpl_base::show::Show for LinkCtx {
    fn show(&self, names: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        match self {
            LinkCtx::Program(root, build) => {
                root.show(names, out);
                build.show(names, out);
            }
            LinkCtx::Run(run) => run.show(names, out),
        }
    }
}

/// `link_body(ctx, k)`: body `k` as link reaches it from `ctx`, lowered and marked lent where
/// it lends: one answer every link of the build reads, never marked again.
pub(crate) struct LinkBody;
impl Query for LinkBody {
    type Key = (LinkCtx, ir::FuncKey);
    type Value = Option<Shared<cpl_link::Reached>>;
    const NAME: &'static str = "link_body";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, (ctx, k): &Self::Key) -> Result<Self::Value, DbError> {
        let got = match ctx {
            LinkCtx::Program(root, build) => {
                let d = db.get::<Declared>(root)?.0;
                let keyed = DbKeyed::program(db, root, build);
                Reached::program(&keyed, build, &*d, root)?.reach_body(k)
            }
            LinkCtx::Run(run) => {
                let d = crate::db_items::DbItems::new(db, &run.scope);
                let keyed = DbKeyed::scoped(db, run.scope.clone(), &run.build, run.tops);
                Reached::run(&keyed, &run.build, &d, run)?.reach_body(k)
            }
        };
        Ok(got.map(Shared))
    }
}

/// Body `k` as link reaches it from `ctx` (`link_body`).
pub(crate) fn link_body(db: &Db, ctx: &LinkCtx, k: &ir::FuncKey) -> Option<Arc<cpl_link::Reached>> {
    answered(db, db.get::<LinkBody>(&(ctx.clone(), k.clone()))).map(|s| s.0)
}
