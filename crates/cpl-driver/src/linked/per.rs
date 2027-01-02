//! Instance answers in local numbers. Reach alone supplies final program numbers.
use super::*;
use cpl_base::msg::Msg;
use cpl_base::show::{Names, Show, Shown};
use cpl_ir::ir::{FuncKey, GlobalRow};
use cpl_ir::whole::DomValue;
use cpl_link::{InstKey, Made, Threaded};
use std::collections::BTreeSet;

type Key = (LinkCtx, InstKey);

pub(crate) fn made(db: &Db, ctx: &LinkCtx, key: &InstKey) -> Arc<Made> {
    if !matches!(key.func, FuncKey::Main | FuncKey::Const(_)) {
        let home = ctx.shared();
        let m = instance(db, &home, key);
        if !m.reads_job || &home == ctx {
            return m;
        }
    }
    instance(db, ctx, key)
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Sizes {
    values: BTreeSet<DomValue>,
    reads_job: bool,
}
impl Show for Sizes {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("sizes", self.values.len());
    }
}

struct Rows;
#[derive(PartialEq)]
pub(super) struct Globals(pub(super) Vec<GlobalRow>);
impl Show for Globals {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("globals", self.0.len());
    }
}
impl Query for Rows {
    type Key = LinkCtx;
    type Value = Shared<Globals>;
    const NAME: &'static str = "domain_rows";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, ctx: &LinkCtx) -> Result<Self::Value, DbError> {
        let top = link_top(db, ctx)?;
        Ok(Shared(Arc::new(Globals(
            top.top.globals.iter().map(|g| g.row.clone()).collect(),
        ))))
    }
}

pub(super) fn rows(db: &Db, ctx: &LinkCtx) -> Result<Arc<Globals>, DbError> {
    // A shared home has no globals and reads no file. Memoizing its empty result by
    // program would leave it (and link_top) alive after the file is removed.
    static EMPTY: std::sync::LazyLock<Arc<Globals>> =
        std::sync::LazyLock::new(|| Arc::new(Globals(Vec::new())));
    match ctx {
        LinkCtx::Shared(..) => Ok(EMPTY.clone()),
        LinkCtx::Program(..) | LinkCtx::Run(..) => Ok(db.get::<Rows>(ctx)?.0),
    }
}

/// A suspended generator depends only on the stability of the slots it
/// walks. Editing another global must not invalidate its ownership IR.
pub(super) struct FixedGlobal;
impl Query for FixedGlobal {
    type Key = (LinkCtx, usize);
    type Value = bool;
    const NAME: &'static str = "fixed_global";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, (ctx, g): &Self::Key) -> Result<bool, DbError> {
        Ok(rows(db, ctx)?.0.get(*g).is_some_and(GlobalRow::fixed))
    }
}

/// The least set of sizes read here or by a callee and not supplied here.
struct Needs;
impl Query for Needs {
    type Key = Key;
    type Value = Option<Sizes>;
    const NAME: &'static str = "needs";
    const STAGE: Topic = Topic::Link;
    fn bottom(_: &Key) -> Option<Self::Value> {
        Some(Some(Sizes::default()))
    }
    fn compute(db: &Computing<Self>, (ctx, k): &Key) -> Result<Self::Value, DbError> {
        let m = made(db, ctx, k);
        if m.reads_job && matches!(ctx, LinkCtx::Shared(..)) {
            return Ok(Some(Sizes {
                reads_job: true,
                ..Sizes::default()
            }));
        }
        let rows = rows(db, ctx)?;
        let mut reads_job = false;
        let values = cpl_link::needs_one(&m, &rows.0, ctx.trace(), |j| {
            let n = needs(db, ctx, j);
            if n.reads_job {
                reads_job = true;
            }
            n.values
        });
        if matches!(ctx, LinkCtx::Shared(..)) && !reads_job {
            reads_job = m.members(k).iter().any(|j| needs(db, ctx, j).reads_job);
        }
        Ok(values.map(|values| Sizes { values, reads_job }))
    }
}
fn needs(db: &Db, ctx: &LinkCtx, k: &InstKey) -> Sizes {
    let n = answered(db, db.get::<Needs>(&(ctx.clone(), k.clone())));
    n.unwrap_or_default()
}

pub(super) fn sizes(db: &Db, ctx: &LinkCtx, k: &InstKey) -> BTreeSet<DomValue> {
    needs(db, ctx, k).values
}

/// The shared home can thread a body only if its entire call graph resolves there.
pub(super) fn home(db: &Db, ctx: &LinkCtx, k: &InstKey) -> LinkCtx {
    // A traced caller can depend on a show edge anywhere in its call graph.
    if ctx.trace().is_some() || matches!(k.func, FuncKey::Main | FuncKey::Case | FuncKey::Const(_))
    {
        return ctx.clone();
    }
    let shared = ctx.shared();
    if needs(db, &shared, k).reads_job {
        ctx.clone()
    } else {
        shared
    }
}

#[derive(PartialEq)]
struct Body(Result<Arc<Threaded>, Box<Msg>>);
impl Show for Body {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        if let Ok(t) = &self.0 {
            t.show(names, out);
        }
    }
}
struct Thread;
impl Query for Thread {
    type Key = Key;
    type Value = Shared<Body>;
    const NAME: &'static str = "threaded";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, at: &Key) -> Result<Self::Value, DbError> {
        let (ctx, k) = at;
        let m = made(db, ctx, k);
        let rows = rows(db, ctx)?;
        let f = db
            .get::<Needs>(at)?
            .and_then(|n| cpl_link::thread_one(&m, &rows.0, &n.values, &|j| sizes(db, ctx, j)))
            .unwrap_or(Err(m.no_domain()));
        Ok(Shared(Arc::new(Body(f.map(Arc::new).map_err(Box::new)))))
    }
}

pub(crate) fn threaded(db: &Db, ctx: &LinkCtx, k: &InstKey) -> Result<Arc<Threaded>, Box<Msg>> {
    let body = db
        .get::<Thread>(&(home(db, ctx, k), k.clone()))
        .map_err(|e| Msg::internal(e.to_string()))?;
    body.0 .0.clone()
}
