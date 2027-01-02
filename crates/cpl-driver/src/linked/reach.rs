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
        let key = super::fn_key(self.db, &self.scope, build, self.tops, f);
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
    Program(FileId, Build, Option<Arc<cpl_link::Trace>>),
    Run(crate::consts::RunKey),
    /// No job's top level: the home of every answer whose making reads none (core-plan P3),
    /// so a program, its constants' runs and its tests share it.
    Shared(Scope, Build),
}
impl LinkCtx {
    pub(crate) fn traced(&self, trace: Arc<cpl_link::Trace>) -> Self {
        let Self::Program(root, build, _) = self else {
            unreachable!("only a program reaches trace instances")
        };
        Self::Program(root.clone(), build.clone(), Some(trace))
    }

    pub(super) fn trace(&self) -> Option<&cpl_link::Trace> {
        match self {
            Self::Program(_, _, trace) => trace.as_deref(),
            Self::Run(_) | Self::Shared(..) => None,
        }
    }

    /// The home of what making reads no top level here.
    pub(crate) fn shared(&self) -> Self {
        match self {
            Self::Program(root, build, _) => {
                Self::Shared(Scope::Program(root.clone()), build.checking())
            }
            Self::Run(run) => Self::Shared(run.scope.clone(), run.build.checking()),
            Self::Shared(..) => self.clone(),
        }
    }
}
impl cpl_base::show::Show for LinkCtx {
    fn show(&self, names: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        match self {
            Self::Program(root, build, trace) => {
                out.field("events", cpl_base::log::Val::Bool(trace.is_some()));
                root.show(names, out);
                build.show(names, out);
            }
            Self::Run(run) => run.show(names, out),
            Self::Shared(scope, build) => {
                scope.show(names, out);
                build.show(names, out);
            }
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
        Ok(in_link(db, ctx, |r, _, _| r.reach_body(k))?.map(Shared))
    }
}

/// Body `k` as link reaches it from `ctx` (`link_body`).
pub(crate) fn link_body(db: &Db, ctx: &LinkCtx, k: &ir::FuncKey) -> Option<Arc<cpl_link::Reached>> {
    answered(db, db.get::<LinkBody>(&(ctx.clone(), k.clone()))).map(|s| s.0)
}

/// What `f` makes of the link `ctx` names: the bodies it reaches, the consts it reads and the
/// fns filling `@role(trace)`.
pub(super) fn in_link<T>(
    db: &Db,
    ctx: &LinkCtx,
    f: impl FnOnce(&Reached, &dyn crate::check::Consts, &[cpl_ty::ty::FnId]) -> T,
) -> Result<T, DbError> {
    use cpl_items::{decls::Role, views::Marks};
    match ctx {
        LinkCtx::Program(root, build, _) => {
            let d = db.get::<Declared>(root)?.0;
            let keyed = DbKeyed::program(db, root, build);
            let r = Reached::program(&keyed, build, &*d, root)?;
            Ok(f(&r, &keyed.values(), Marks::role_fns(&*d, Role::Trace)))
        }
        LinkCtx::Run(run) => {
            let d = declared(db, &run.scope)?;
            let keyed = DbKeyed::scoped(db, run.scope.clone(), &run.build, run.tops);
            let r = Reached::run(&keyed, &run.build, &*d, run)?;
            Ok(f(&r, &run.values(db), Marks::role_fns(&*d, Role::Trace)))
        }
        LinkCtx::Shared(scope, build) => {
            let d = declared(db, scope)?;
            let keyed = DbKeyed::scoped(db, scope.clone(), build, false);
            let r = Reached::shared(&keyed, build, &*d, ctx.clone());
            Ok(f(&r, &keyed.values(), Marks::role_fns(&*d, Role::Trace)))
        }
    }
}

/// `grown(ctx, at)`: `at`'s closure sets in the link `ctx` names, the least fixpoint from
/// empty over the answers it reads back (ir.md 2b).
pub(crate) struct GrownSets;
impl Query for GrownSets {
    type Key = (LinkCtx, cpl_link::Pend);
    type Value = cpl_link::Grown;
    const NAME: &'static str = "grown";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, (ctx, at): &Self::Key) -> Result<Self::Value, DbError> {
        in_link(db, ctx, |r, values, trace| {
            r.with_inputs(trace, values, |v| cpl_link::grow(v, at))
        })
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(cpl_link::Grown::default())
    }
}

/// `at`'s closure sets in the link `ctx` names (`grown`).
pub(crate) fn grown(db: &Db, ctx: &LinkCtx, at: &cpl_link::Pend) -> cpl_link::Grown {
    let read = db.get::<GrownSets>(&(ctx.clone(), at.clone()));
    answered(db, read)
}

/// `instance(ctx, key)`: instance `key` as its key alone makes it in the link `ctx` names, its
/// callees and consts by its own numbers, which only a job's reach numbers (ir.md 2b).
pub(crate) struct InstanceOf;
impl Query for InstanceOf {
    type Key = (LinkCtx, cpl_link::InstKey);
    type Value = Shared<cpl_link::Made>;
    const NAME: &'static str = "instance";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, (ctx, key): &Self::Key) -> Result<Self::Value, DbError> {
        in_link(db, ctx, |r, values, trace| {
            r.with_inputs(trace, values, |v| {
                Shared(Arc::new(cpl_link::instance(v, key)))
            })
        })
    }
}

/// Instance `key` in the link `ctx` names (`instance`): none made where it has no answer.
pub(crate) fn instance(db: &Db, ctx: &LinkCtx, key: &cpl_link::InstKey) -> Arc<cpl_link::Made> {
    let read = db.get::<InstanceOf>(&(ctx.clone(), key.clone()));
    answered_or(db, read.map(|s| s.0), Arc::default())
}

/// `link_top(ctx)`: what every link from `ctx`'s top level shares, made once.
pub(crate) struct LinkTopOf;
impl Query for LinkTopOf {
    type Key = LinkCtx;
    type Value = Shared<crate::reached::LinkTop>;
    const NAME: &'static str = "link_top";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, ctx: &Self::Key) -> Result<Self::Value, DbError> {
        use crate::reached::LinkTop;
        let t = match ctx {
            LinkCtx::Program(root, build, _) => {
                let d = db.get::<Declared>(root)?.0;
                let keyed = DbKeyed::program(db, root, build);
                let (top, low) = keyed.top_of(root)?;
                LinkTop::of(db, &*d, &top, &low, keyed.global_puts())
            }
            LinkCtx::Run(run) => {
                let d = declared(db, &run.scope)?;
                let keyed = DbKeyed::scoped(db, run.scope.clone(), &run.build, run.tops);
                let (top, low) = keyed.run_of(run)?;
                LinkTop::of(db, &*d, &top, &low, DbKeyed::run_puts(&top.adds))
            }
            LinkCtx::Shared(..) => LinkTop::none(),
        };
        Ok(Shared(Arc::new(t)))
    }
}

/// What every link from `ctx`'s top level shares (`link_top`).
pub(crate) fn link_top(db: &Db, ctx: &LinkCtx) -> Result<Arc<crate::reached::LinkTop>, DbError> {
    Ok(db.get::<LinkTopOf>(ctx)?.0)
}
