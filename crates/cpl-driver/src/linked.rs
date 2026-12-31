//! The build of one program (handbook/design/next/incremental.md, "Whole-program steps"):
//! `program(BuildKey)`, keyed by the root file and what changes the program built from it. Its
//! compute runs the whole pipeline (`compile`) until decls, check and lower answer per item;
//! the `cpl-dev` crate move makes it read `generic(ItemId)` and link's per-item answers, and
//! `next_snapshot_keyed_queries` counts it until then.
use crate::front::items::Source;
use crate::program::Program;
use crate::Diag;
use cpl_base::build::{Build, Checks, Entry, Judge, RootSet};
use cpl_base::ids::FileId;
use cpl_base::log::Topic;
use cpl_db::db::{Computing, Db, DbError, Query};

pub(crate) mod canon;
mod const_queries;
pub(crate) mod lower;
mod lowered;
pub(crate) mod opt;
mod own_check;
pub(crate) mod per;
mod reach;
#[cfg(test)]
pub(crate) use reach::InstanceOf;
pub(crate) use reach::{grown, instance, link_body, link_top, LinkCtx};
mod staged;
pub use const_queries::{ConstAt, ConstBatch, ConstReads, ConstValue};
pub(crate) use const_queries::{MarkedRunTop, RunTop};
pub use lowered::*;
pub use own_check::{OwnCheck, OwnErrors};
pub(crate) use staged::{Optimized, Staged};
use std::sync::Arc;

/// What a build is of: the root file, and each setting that changes the program built from it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BuildKey {
    pub root: FileId,
    /// Its runs report the semantic events, for trace.
    pub events: bool,
    /// Every `@fast` fn runs its CP body, not its op.
    pub bodies: bool,
    pub judge: Option<Judge>,
    pub checks: Checks,
    /// Where the run starts, so a test's build and the program's never share a link.
    pub entry: Entry,
    /// The fns its runs may start in: main, or a session's every callable fn too.
    pub roots: RootSet,
    /// Only the optimizer's first N transforms run (`--opt-limit`).
    pub opt_limit: Option<usize>,
}

pub use crate::front::queries::{declared, Declared, Scope, StdDeclared};
pub use cpl_db::db::Shared;

/// A built program, or every diagnostic that stops it, in layer order. Two builds are the
/// same answer only as the same allocation, so a rebuilt program counts as changed.
#[derive(Clone)]
pub struct Built(pub Result<Arc<Program>, Arc<[Diag]>>);

impl PartialEq for Built {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Ok(a), Ok(b)) => Arc::ptr_eq(a, b),
            (Err(a), Err(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for Built {}

/// `program(BuildKey)`: the root file built, with the optimized fns its runs use.
pub struct Linked;
impl Query for Linked {
    type Key = BuildKey;
    type Value = Built;
    const NAME: &'static str = "program";
    const STAGE: Topic = Topic::Opt;
    fn compute(db: &Computing<Self>, job: &BuildKey) -> Result<Built, DbError> {
        if db.input::<Source>(&job.root)?.is_none() {
            return Ok(Built(Err(Arc::from(Vec::new()))));
        }
        let mut c = match db.get::<Optimized>(job)?.of() {
            Ok(c) => (*c).clone(),
            Err(ds) => return Ok(Built(Err(ds))),
        };
        crate::staged::placed_lines(db, &job.root, &mut c);
        if job.bodies {
            c.without_fast();
        }
        Ok(Built(Ok(Arc::new(Program(c)))))
    }
}

/// `top(root, build)`: the program's top level, checked as one answer, since a later statement
/// can still fix an earlier value's type (`var v = []` then `v.push(3)`). No fn body is checked
/// for it; each is its own `body` answer.
pub struct Top;
impl Query for Top {
    type Key = (FileId, Build);
    type Value = Shared<crate::check::BodyAnswer>;
    const NAME: &'static str = "top";
    const STAGE: Topic = Topic::Check;
    fn compute(db: &Computing<Self>, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        debug_assert!(
            *build == build.typing(),
            "the top level reads no judge or checks (W3)"
        );
        let scope = Scope::Program(root.clone());
        let d = crate::db_items::DbItems::new(db, &scope);
        let bodies = crate::check_cx::DbBodies::new(db, &scope);
        let keyed = DbKeyed::alone(db, scope.clone(), build);
        let values = keyed.values();
        let seed = db
            .get::<crate::db_items::DeclSeed>(&(scope, build.clone()))?
            .0;
        let c = crate::db_items::alone_checker(
            crate::CheckCx {
                d: &d,
                bodies: &bodies,
                consts: &values,
                keyed: &keyed,
            },
            build.clone(),
        );
        Ok(Shared(Arc::new(
            crate::db_items::seeded(c, &seed, &seed.statements).finish(),
        )))
    }
}

/// `tops(root)`: each of the program's top-level values, the global it binds and its type, from
/// the top level's answer.
pub struct Tops;
impl Query for Tops {
    type Key = (FileId, Build);
    type Value = Arc<[(cpl_ty::ty::TopValueId, crate::check::Local)]>;
    const NAME: &'static str = "tops";
    const STAGE: Topic = Topic::Check;
    fn compute(db: &Computing<Self>, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        let top = db.get::<Top>(&(root.clone(), build.clone()))?;
        Ok((top.0.typed.locals.iter())
            .filter_map(|l| Some((l.binds?, l.clone())))
            .collect())
    }
}

/// `top_read(root, build)`: what a body checked after the top level reads of the top level's
/// answer, so a top-level edit that leaves it equal checks no body again (db.md, early cutoff).
pub struct TopRead;
impl Query for TopRead {
    type Key = (FileId, Build);
    type Value = Shared<crate::check::TopRead>;
    const NAME: &'static str = "top_read";
    const STAGE: Topic = Topic::Check;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let mut read = db.get::<Top>(key)?.0.top_read();
        // A body declares a fresh domain it reads itself (`Infer::load_fresh`), so a new one
        // changes no body's read.
        let d = crate::db_items::DbItems::new(db, &Scope::Program(key.0.clone()));
        read.domains
            .retain(|(c, _)| !<_ as cpl_items::views::DomFacts>::fresh_dom(&d, c));
        Ok(Shared(Arc::new(read)))
    }
}

/// `top_value_read(root, build, t)`: what a body naming top-level value `t` reads of the top
/// level's answer (`value_read`), so a new top-level lambda reruns only the bodies whose values
/// name it (items.md I4c).
pub struct TopValueRead;
impl Query for TopValueRead {
    type Key = (FileId, Build, cpl_ty::ty::TopValueId);
    type Value = Shared<crate::check::TopRead>;
    const NAME: &'static str = "top_value_read";
    const STAGE: Topic = Topic::Check;
    fn compute(db: &Computing<Self>, (root, build, t): &Self::Key) -> Result<Self::Value, DbError> {
        let key = (root.clone(), build.clone());
        let read = match db.get::<Global>(&(root.clone(), build.clone(), *t))? {
            Some(row) => db.get::<Top>(&key)?.0.value_read(*t, &row.ty),
            None => crate::check::TopRead::default(),
        };
        Ok(Shared(Arc::new(read)))
    }
}

// An answer a check reads: a key's missing input is answered `None` and said by the check that
// reads the same input; a failed answer is read as none and said in the log (`answered`).
use crate::answered::{answered, answered_or};

/// `ret(scope, f)`: the result the body of `-> _` fn `f` fixes (R02.9.3), from a check of that
/// body alone (structure.md change 1b), so a caller's answer does not depend on which bodies were
/// checked before it. A cycle of them is the cycle error at each, which a check reads as the
/// result as declared; `ret_cycle` says the program's error (R02.9.7).
pub struct Ret;
impl Query for Ret {
    type Key = (Scope, Build, cpl_ty::ty::FnId);
    type Value = Option<cpl_ty::ty::Ty>;
    const NAME: &'static str = "ret";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, f): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let d = crate::db_items::DbItems::new(db, scope);
        let bodies = crate::check_cx::DbBodies::new(db, scope);
        let build = build.clone();
        let keyed = DbKeyed::alone(db, scope.clone(), &build);
        let values = keyed.values();
        let checker = crate::db_items::alone_checker(
            crate::CheckCx {
                d: &d,
                bodies: &bodies,
                consts: &values,
                keyed: &keyed,
            },
            build,
        );
        Ok(checker.finish_ret(*f))
    }
}

/// `needs_array(scope, build, f)`: the parameters fn `f`'s body uses as domains (R08.2.4), the
/// one fact a caller's check reads of another fn's body, so a callee body edit that keeps them
/// checks no caller again (items.md I4a). `None` on a cycle through `f`'s body.
pub struct NeedsArray;
impl Query for NeedsArray {
    type Key = (Scope, Build, cpl_ty::ty::FnId);
    type Value = Option<Vec<usize>>;
    const NAME: &'static str = "needs_array";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, f): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        match db.read_cycle::<Body>(&(scope.clone(), build.clone(), false, *f)) {
            Ok(Some(a)) => Ok(Some(a.0.needs_array.clone())),
            Ok(None) => Ok(Some(Vec::new())),
            Err(DbError::Cycle { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// `body(scope, build, tops, f)`: fn `f`'s own body checked alone (structure.md change 1b), so
/// link reads the same answer whichever bodies were checked before it. `tops` says whether it
/// reads the program's top-level values (`global`); a constant's run reads them only where the
/// check asking for it does.
pub struct Body;
impl Query for Body {
    type Key = (Scope, Build, bool, cpl_ty::ty::FnId);
    type Value = Option<Shared<crate::check::BodyAnswer>>;
    const NAME: &'static str = "body";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, f): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        debug_assert!(
            *build == build.typing(),
            "a body reads no judge or checks (W3)"
        );
        // A dropped fn's id may still be asked for while a kept answer is checked.
        if !crate::db_items::DbItems::new(db, scope).declares(*f) {
            return Ok(None);
        }
        let a = fresh_inside(db, scope, build, *tops, |c| c.finish_body(*f))?;
        Ok(a.map(|a| Shared(Arc::new(a))))
    }
}

/// `uses(scope, f)`: fn `f`'s own body checked alone, as `requires` reads it: its own open
/// `@reject` requirements and its generic calls.
pub struct Uses;
impl Query for Uses {
    type Key = (Scope, Build, bool, cpl_ty::ty::FnId);
    type Value = Option<Shared<crate::check::Uses>>;
    const NAME: &'static str = "uses";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, f): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        // The `body` answer at the same `tops`, so a body is checked once for both.
        let build = build.clone();
        let a = db
            .get::<Body>(&(scope.clone(), build, *tops, *f))?
            .map(|s| s.0);
        // Read item by item, so an edit elsewhere leaves a std fn's `uses` standing.
        let d = crate::db_items::DbItems::new(db, scope);
        let hole = |g| cpl_items::views::FnFacts::ret_hole(&d, g);
        let uses = |a: Arc<crate::check::BodyAnswer>| crate::check::Uses::of(*f, &a, &d, &hole);
        Ok(a.map(|a| Shared(Arc::new(uses(a)))))
    }
}

/// `requires(scope, f)`: what `f`'s callers decide of the `@reject`ed defaults it takes, its
/// callees' still open at its type parameters included (R06.4.17). The fns of a call cycle
/// settle together, as the least fixpoint from none.
pub struct Requires;
impl Query for Requires {
    type Key = (Scope, Build, bool, cpl_ty::ty::FnId);
    type Value = Shared<crate::check::Inherited>;
    const NAME: &'static str = "requires";
    const STAGE: Topic = Topic::Check;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let Some(uses) = db.get::<Uses>(key)? else {
            return Ok(Shared(Arc::default()));
        };
        let callee = |g| {
            let got = db.get::<Requires>(&fn_key(db, &key.0, &key.1, key.2, g));
            got.map_or_else(|_| Vec::new(), |s| s.0.requires.clone())
        };
        Ok(Shared(Arc::new(crate::check::inherited(&uses.0, &callee))))
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(Shared(Arc::default()))
    }
}

/// `ret_cycle(scope, f)`: the error of the cycle of `_`-result fns whose first fn is `f`
/// (R02.9.7), from the bodies of the fns `f`'s result reaches.
pub struct RetCycle;
impl Query for RetCycle {
    type Key = (Scope, Build, bool, cpl_ty::ty::FnId);
    type Value = Option<cpl_items::diag::Msg>;
    const NAME: &'static str = "ret_cycle";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, f): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let uses =
            |g| answered(db, db.get::<Uses>(&fn_key(db, scope, build, *tops, g))).map(|s| s.0);
        Ok(crate::check::ret_cycle(*f, &uses))
    }
}

/// Whether fn `g`'s body reads a value `scope`'s top level binds: as its key says
/// (`fn_key`), so never for a std fn.
pub(crate) fn reads_top(db: &Db, scope: &Scope, build: &Build, g: cpl_ty::ty::FnId) -> bool {
    fn_key(db, scope, build, true, g).2
}

/// Fn `g`'s key as `scope`'s queries ask for it: a std fn's is std's own, which reads nothing
/// of the program or its entry (W3), so every program and tool build shares its answers. A
/// program fn reading no top-level value is asked without the top level (`reads_top`), so a
/// program and its constants' runs share its answers.
pub(crate) fn fn_key(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
    g: cpl_ty::ty::FnId,
) -> (Scope, Build, bool, cpl_ty::ty::FnId) {
    let of_std = matches!(scope, Scope::Program(_))
        && (db.get::<StdDeclared>(&())).is_ok_and(|s| s.0.fns.key_of(g.0).is_some());
    match of_std {
        // Which entry a build starts at moves only the program's top level, never std's.
        true => (
            Scope::Std,
            Build {
                entry: Entry::Program,
                ..build.clone()
            },
            false,
            g,
        ),
        false => {
            let reads = |b: &Build| db.get::<ReadsTop>(&(scope.clone(), b.typing(), g));
            let tops = tops && matches!(scope, Scope::Program(_)) && reads(build).unwrap_or(true);
            (scope.clone(), build.clone(), tops, g)
        }
    }
}

/// `growing(scope)`: the E0319 errors of each fn of `scope` (R08.2.10), each fn's own first
/// growing calls of the cycles the scope's bodies make; std's fns are std's scope's to say.
pub struct Growing;
impl Query for Growing {
    type Key = (Scope, Build, bool);
    type Value = Shared<std::collections::BTreeMap<cpl_ty::ty::FnId, Vec<cpl_items::diag::Msg>>>;
    const NAME: &'static str = "growing";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let uses =
            |g| answered(db, db.get::<Uses>(&fn_key(db, scope, build, *tops, g))).map(|s| s.0);
        let d = declared(db, scope)?;
        let roots: Vec<_> = match scope {
            Scope::Std => d.fns.ids().collect(),
            Scope::Program(_) => {
                let std = db.get::<StdDeclared>(&())?.0;
                // Only bodies said alone root the search: a fn made for a record or written by
                // the compiler grows only through a written fn's generic call, which reaches it.
                (d.fns.ids())
                    .filter(|g| !std.fns.has(*g) && crate::answered_alone(&*d, *g))
                    .collect()
            }
        };
        Ok(Shared(Arc::new(crate::check::growing(&roots, &uses))))
    }
}

/// `expansive(scope, f)`: the E0319 errors of `f`'s calls that are a growing cycle's first.
pub struct Expansive;
impl Query for Expansive {
    type Key = (Scope, Build, bool, cpl_ty::ty::FnId);
    type Value = Vec<cpl_items::diag::Msg>;
    const NAME: &'static str = "expansive";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, f): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let all = db.get::<Growing>(&(scope.clone(), build.clone(), *tops))?;
        Ok(all.0.get(f).cloned().unwrap_or_default())
    }
}

/// `lends(scope, build, tops, f)`: what fn `f` lends its callers ([`own::LendSig`]),
/// from its own body lowered and marked against what each fn it calls lends. A recursive cycle
/// settles as the least fixpoint from no marks. `tops` says whether the body read the program's
/// top-level values (`global`); the globals are then as the top level's marks left them.
pub struct Lends;
impl Query for Lends {
    type Key = (Scope, Build, bool, cpl_ty::ty::FnId);
    type Value = Option<crate::own::LendSig>;
    const NAME: &'static str = "lends";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        Ok(marked(db, key)?.and_then(|(_, mut sigs)| sigs.remove(&key.3)))
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(None)
    }
}

/// A body group marked, in declaration order, and what each declared fn's body in it lends.
type MarkedGroup = (
    Vec<cpl_ir::ir::Func<cpl_ty::ty::Ty>>,
    std::collections::BTreeMap<cpl_ty::ty::FnId, crate::own::LendSig>,
);

/// Fn `f`'s group lowered and marked against what each fn it calls lends, with the marks.
fn marked(
    db: &Db,
    (scope, build, tops, f): &(Scope, Build, bool, cpl_ty::ty::FnId),
) -> Result<Option<MarkedGroup>, DbError> {
    let d = crate::db_items::DbItems::new(db, scope);
    let Some(low) = db.get::<Lowered>(&fn_key(db, scope, &build.typing(), *tops, *f))? else {
        return Ok(None);
    };
    let read = read_globals(db, scope, true)?;
    let tys: Vec<cpl_ty::ty::Ty> = read.iter().map(|g| g.ty.clone()).collect();
    let mut group = low.0.funcs.to_vec();
    // Only a body that names a global reads the marks the top level puts in them.
    let marked = match (scope, tops) {
        (Scope::Program(root), true) if crate::own::names_a_global(&mut group) => {
            db.get::<MarkedGlobals>(&(root.clone(), build.clone()))?
        }
        _ => None,
    };
    let mut globals = marked.unwrap_or(tys);
    let mutable: Vec<bool> = read.iter().map(|g| g.mutable).collect();
    let lends = DbLends {
        db,
        scope: scope.clone(),
        build: build.clone(),
        tops: *tops,
    };
    let view = crate::inputs::OwnView(&d);
    let (group, sigs) = crate::own::mark_group(&view, group, &mut globals, &mutable, &lends);
    Ok(Some((group, sigs)))
}

/// What `answer` makes of a fresh checker of `scope` that checks nothing it does not ask for,
/// that reads the program's top-level values (`global`) when `tops`.
fn fresh_inside<T>(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
    answer: impl for<'c> FnOnce(crate::check::Checker<'c>) -> T,
) -> Result<T, DbError> {
    let d = crate::db_items::DbItems::new(db, scope);
    let bodies = crate::check_cx::DbBodies::new(db, scope);
    let mut keyed = match scope {
        Scope::Program(root) => DbKeyed::program(db, root, build),
        Scope::Std => DbKeyed::std(db, build),
    };
    keyed.tops &= tops;
    keyed.by_key = true;
    let values = keyed.values();
    let checker = crate::db_items::alone_checker(
        crate::CheckCx {
            d: &d,
            bodies: &bodies,
            consts: &values,
            keyed: &keyed,
        },
        build.clone(),
    );
    Ok(answer(checker))
}

/// The keyed answers of `scope`, as a check reads them.
pub(crate) struct DbKeyed<'a> {
    db: &'a Db,
    scope: Scope,
    /// Whether a top-level value reads as `global` answers it. The whole top level's check,
    /// and the checks it may ask for (`ret`, `const_value`), work out the values themselves: a
    /// `_` result is a body's domain and a library const reads no program value, so neither
    /// answer depends on a value's type.
    tops: bool,
    /// Whether a check reads each top-level value it names by key (`Keyed::by_key`): every fn
    /// body does, and a top level the program reads; a top level checked alone makes them all.
    by_key: bool,
    /// The build the instances and walks it asks for are checked under.
    build: Build,
}
impl<'a> DbKeyed<'a> {
    /// Fn `f`'s key in the per-fn answers this check reads.
    fn at(&self, f: cpl_ty::ty::FnId) -> <Body as Query>::Key {
        self.body_key(&self.build, f)
    }
    /// Fn `f`'s `body` key under `build` (`fn_key`).
    fn body_key(&self, build: &Build, f: cpl_ty::ty::FnId) -> <Body as Query>::Key {
        fn_key(self.db, &self.scope, &build.typing(), self.tops, f)
    }
    pub(crate) fn program(db: &'a Db, root: &FileId, build: &Build) -> Self {
        let (scope, tops, build) = (Scope::Program(root.clone()), true, build.checking());
        DbKeyed {
            db,
            scope,
            tops,
            by_key: true,
            build,
        }
    }
    pub(crate) fn std(db: &'a Db, build: &Build) -> Self {
        DbKeyed::alone(db, Scope::Std, build)
    }
    /// The answers of `scope` under `build`, reading top-level values when `tops`.
    pub(crate) fn scoped(db: &'a Db, scope: Scope, build: &Build, tops: bool) -> Self {
        let alone = DbKeyed::alone(db, scope, build);
        DbKeyed {
            tops,
            by_key: alone.by_key || tops,
            ..alone
        }
    }
    /// The constant values a check with these answers reads.
    pub(crate) fn values(&self) -> crate::consts::Values<'a> {
        crate::consts::Values {
            db: self.db,
            scope: self.scope.clone(),
            build: self.build.typing(),
            tops: self.tops,
            within: crate::consts::Within::default(),
        }
    }
    pub(crate) fn alone(db: &'a Db, scope: Scope, build: &Build) -> Self {
        let (tops, build) = (false, build.checking());
        DbKeyed {
            db,
            by_key: matches!(scope, Scope::Std),
            scope,
            tops,
            build,
        }
    }
}
impl<'a> DbKeyed<'a> {
    /// The program at `root`'s top level under this build: its `top` answer, and that answer
    /// lowered and marked (`marked_top`).
    /// A constant's run's top level: its answer, and its lowering marked.
    pub(crate) fn run_of(
        &self,
        run: &crate::consts::RunKey,
    ) -> Result<(Arc<crate::check::BodyAnswer>, Arc<crate::lower::Lowered>), DbError> {
        Ok((
            self.db.get::<RunTop>(run)?.0,
            self.db.get::<MarkedRunTop>(run)?.0,
        ))
    }
    /// The database these answers come from, which keeps what keys name by hash.
    pub(crate) fn db(&self) -> &'a Db {
        self.db
    }
    pub(crate) fn top_of(
        &self,
        root: &FileId,
    ) -> Result<(Arc<crate::check::BodyAnswer>, Arc<crate::lower::Lowered>), DbError> {
        let key = (root.clone(), self.build.clone());
        Ok((
            self.db.get::<Top>(&(root.clone(), self.build.typing()))?.0,
            self.db.get::<MarkedTop>(&key)?.0,
        ))
    }
    /// Library const `c`'s answer (`const_value`).
    pub(crate) fn const_answer(
        &self,
        c: cpl_base::ids::ItemNo,
    ) -> Option<Arc<crate::check::ConstAnswer>> {
        let got = self
            .db
            .get::<ConstValue>(&(self.scope.clone(), self.build.typing(), c));
        answered(self.db, got).map(|s| s.0)
    }
    /// Fn `f`'s body under `build`, read as this check reads the top level (`body`).
    /// Checks the bodies of `fns` under `build` side by side (`Db::each`), each its own `body`
    /// answer, so reading them in order afterwards reads what is already answered.
    pub(crate) fn check_bodies(&self, build: &Build, fns: &[cpl_ty::ty::FnId]) {
        self.db.each(fns, |db, &f| {
            let _ = db.get::<Body>(&self.body_key(build, f));
        });
    }
    pub(crate) fn body_answer(
        &self,
        build: &Build,
        f: cpl_ty::ty::FnId,
    ) -> Option<Arc<crate::check::BodyAnswer>> {
        answered(self.db, self.db.get::<Body>(&self.body_key(build, f))).map(|s| s.0)
    }
    /// Fn `f`'s body under `build` lowered alone (`lowered`).
    pub(crate) fn lowered_answer(
        &self,
        build: &Build,
        f: cpl_ty::ty::FnId,
    ) -> Option<Arc<crate::lower::Lowered>> {
        let key = fn_key(self.db, &self.scope, &build.typing(), self.tops, f);
        answered(self.db, self.db.get::<Lowered>(&key)).map(|s| s.0)
    }
    /// Library const `c`'s initializer lowered alone (`lowered_const`).
    pub(crate) fn lowered_const(
        &self,
        c: cpl_base::ids::ItemNo,
    ) -> Option<Arc<crate::lower::Lowered>> {
        let got = self
            .db
            .get::<LoweredConst>(&(self.scope.clone(), self.build.typing(), c));
        answered(self.db, got).map(|s| s.0)
    }
    /// The context copy `ask` under `build`, checked alone from its ask.
    pub(crate) fn copy_answer(
        &self,
        build: &Build,
        ask: &crate::check::CopyAsk,
    ) -> Option<Arc<crate::check::BodyAnswer>> {
        let key = (self.scope.clone(), build.typing(), self.tops, ask.clone());
        answered(self.db, self.db.get::<CopyBody>(&key).map(Some)).map(|s| s.0)
    }
    /// What the scope's bodies put in each global's fn-value sets (`global_sets`), whether a
    /// job reaches them or not.
    pub(crate) fn global_puts(
        &self,
    ) -> std::collections::BTreeMap<(usize, usize), cpl_ty::ty::SetTy> {
        let key = (self.scope.clone(), self.build.clone(), self.tops);
        let got = self.db.get::<own_check::GlobalSets>(&key).map(Some);
        answered(self.db, got).map_or_else(Default::default, |s| s.0.puts().clone())
    }
    /// What a constant's run puts in each global's fn-value sets: only what its slice of the
    /// top level, `top`, puts there. A fn's body may name the constant in a type
    /// (`type Z = Mod<P>`), so the constant's value never reads what fns put.
    pub(crate) fn run_puts(
        top: &cpl_ty::ty::SetAdds,
    ) -> std::collections::BTreeMap<(usize, usize), cpl_ty::ty::SetTy> {
        top.globals.clone()
    }
    /// The context copy `ask` under `build`, lowered alone (`lowered_copy`).
    pub(crate) fn lowered_copy(
        &self,
        build: &Build,
        ask: &crate::check::CopyAsk,
    ) -> Option<Arc<crate::lower::Lowered>> {
        let key = (self.scope.clone(), build.typing(), self.tops, ask.clone());
        answered(self.db, self.db.get::<LoweredCopy>(&key).map(Some)).map(|s| s.0)
    }
    /// What each fn lends, as the bodies this check asks for are answered.
    pub(crate) fn lends(&self) -> DbLends<'a> {
        DbLends {
            db: self.db,
            scope: self.scope.clone(),
            build: self.build.clone(),
            tops: self.tops,
        }
    }
}
impl crate::check::Keyed for DbKeyed<'_> {
    fn log(&self) -> cpl_base::log::Log<'_> {
        self.db.log()
    }
    fn needs_array(&self, f: cpl_ty::ty::FnId) -> Option<Vec<usize>> {
        let key = (self.scope.clone(), self.build.typing(), f);
        match self.db.read_cycle::<NeedsArray>(&key) {
            Ok(a) => a,
            Err(DbError::Cycle { .. }) => None,
            Err(e) => answered_or(self.db, Err(e), Some(Vec::new())),
        }
    }
    fn konst(&self, c: cpl_base::ids::ItemNo) -> Option<Arc<crate::check::ConstAnswer>> {
        let key = (self.scope.clone(), self.build.typing(), c);
        match self.db.read_cycle::<ConstValue>(&key) {
            Ok(a) => a.map(|s| s.0),
            Err(DbError::Cycle { .. }) => None,
            Err(e) => answered::<Option<Shared<_>>>(self.db, Err(e)).map(|s| s.0),
        }
    }
    fn expansive(&self, f: cpl_ty::ty::FnId) -> Vec<cpl_items::diag::Msg> {
        // Its own scope's: std's fns are std's to say, and `growing(std)` checks all of std.
        let key = (self.scope.clone(), self.build.typing(), self.tops, f);
        answered(self.db, self.db.get::<Expansive>(&key))
    }
    fn ret(&self, f: cpl_ty::ty::FnId) -> Option<cpl_ty::ty::Ty> {
        let key = (self.scope.clone(), self.build.typing(), f);
        match self.db.read_cycle::<Ret>(&key) {
            Ok(t) => t,
            // A cycle of `-> _` fns: each reads its result as declared, and `ret_cycle` says
            // the error (R02.9.7).
            Err(DbError::Cycle { .. }) => None,
            Err(e) => answered(self.db, Err(e)),
        }
    }
    fn inherited(&self, f: cpl_ty::ty::FnId) -> Option<std::sync::Arc<crate::check::Inherited>> {
        answered(self.db, self.db.get::<Requires>(&self.at(f)).map(Some)).map(|s| s.0)
    }
    fn ret_cycle(&self, f: cpl_ty::ty::FnId) -> Option<cpl_items::diag::Msg> {
        answered(self.db, self.db.get::<RetCycle>(&self.at(f)))
    }
    fn top(&self) -> Option<Arc<crate::check::TopRead>> {
        let Scope::Program(root) = &self.scope else {
            return None;
        };
        let asked = self
            .tops
            .then(|| self.db.get::<TopRead>(&(root.clone(), self.build.typing())));
        answered(self.db, asked?.map(Some)).map(|t| t.0)
    }
    /// A body checked without the top level reads each value it names as `top_global`, so an
    /// added `let` reruns no body that does not name it.
    fn by_key(&self) -> bool {
        self.by_key
    }
    fn top_of(&self, t: cpl_ty::ty::TopValueId) -> Option<Arc<crate::check::TopRead>> {
        let Scope::Program(root) = &self.scope else {
            return None;
        };
        let asked = (self.tops)
            .then(|| (self.db).get::<TopValueRead>(&(root.clone(), self.build.typing(), t)));
        answered(self.db, asked?.map(Some)).map(|t| t.0)
    }
    fn global(&self, t: cpl_ty::ty::TopValueId) -> Option<crate::check::Local> {
        let Scope::Program(root) = &self.scope else {
            return None;
        };
        if !self.tops {
            let d = crate::db_items::DbItems::new(self.db, &self.scope);
            return d.top_value_at(t).map(|v| crate::check::top_global(&d, &v));
        }
        let asked = (self.db).get::<Global>(&(root.clone(), self.build.typing(), t));
        answered(self.db, asked)
    }
}

/// `global(root, id)`: the global the program's top-level value `id` binds and its type. A body
/// checked on its own reads a top-level value through this (structure.md change 1b), so its
/// answer does not depend on which bodies were checked before it.
pub struct Global;
impl Query for Global {
    type Key = (FileId, Build, cpl_ty::ty::TopValueId);
    type Value = Option<crate::check::Local>;
    const NAME: &'static str = "global";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (root, build, id): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let tops = db.get::<Tops>(&(root.clone(), build.clone()))?;
        Ok(tops.iter().find(|t| t.0 == *id).map(|t| t.1.clone()))
    }
}
