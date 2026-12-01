//! The build of one program (handbook/design/next/incremental.md, "Whole-program steps"):
//! `program(BuildKey)`, keyed by the root file and what changes the program built from it. Its
//! compute runs the whole pipeline (`compile`) until decls, check and lower answer per item;
//! the `cpl-next` crate move makes it read `generic(ItemId)` and link's per-item answers, and
//! `next_snapshot_keyed_queries` counts it until then.
use crate::facade::Program;
use crate::front::items::Source;
use crate::{compile, Diag};
use cpl_contract::FileId;
use cpl_next_base::build::{Build, Checks, Entry, Judge};
use cpl_next_db::db::{Db, DbError, Query};

pub use crate::front::set_std;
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
}

pub use crate::front::queries::{declared, loaded, Declared, Scope, StdDeclared};
pub use cpl_next_db::db::Shared;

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
    fn compute(db: &Db, job: &BuildKey) -> Result<Built, DbError> {
        if db.input::<Source>(&job.root)?.is_none() {
            return Ok(Built(Err(Arc::from(Vec::new()))));
        }
        let built = compile(
            db,
            &job.root,
            job.events,
            &Build {
                judge: job.judge.clone(),
                checks: job.checks,
                entry: job.entry.clone(),
            },
        );
        Ok(Built(
            (built.map(|mut c| {
                if job.bodies {
                    c.without_fast();
                }
                Arc::new(Program(c))
            }))
            .map_err(Arc::from),
        ))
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
    fn compute(db: &Db, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        let d = db.get::<Declared>(root)?.0;
        let loaded = crate::front::load(db, root);
        let keyed = DbKeyed::alone(db, Scope::Program(root.clone()), build);
        let values = keyed.values();
        let c = crate::checker(
            &d,
            &loaded,
            crate::check::Answers {
                consts: &values,
                keyed: &keyed,
            },
            build.clone(),
            &crate::check::Ids::default(),
            Some(crate::Seed { top: &d.statements }),
        );
        Ok(Shared(Arc::new(c.finish())))
    }
}

/// `tops(root)`: each of the program's top-level values, the global it binds and its type, from
/// the top level's answer.
pub struct Tops;
impl Query for Tops {
    type Key = (FileId, Build);
    type Value = Arc<[(cpl_next_ty::ty::TopValueId, crate::check::Local)]>;
    const NAME: &'static str = "tops";
    fn compute(db: &Db, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        let top = db.get::<Top>(&(root.clone(), build.clone()))?;
        Ok((top.0.typed.locals.iter())
            .filter_map(|l| Some((l.binds?, l.clone())))
            .collect())
    }
}

/// `const_value(root, c)`: library const `c` checked alone, whichever body reads it
/// (structure.md change 1b).
pub struct ConstValue;
impl Query for ConstValue {
    type Key = (Scope, Build, cpl_next_base::ids::ItemNo);
    type Value = Option<Shared<crate::check::ConstAnswer>>;
    const NAME: &'static str = "const_value";
    fn compute(db: &Db, (scope, build, c): &Self::Key) -> Result<Self::Value, DbError> {
        let d = declared(db, scope)?;
        let loaded = loaded(db, scope);
        let build = build.clone();
        let keyed = DbKeyed::alone(db, scope.clone(), &build);
        let values = keyed.values();
        let ids = crate::check::Ids::default();
        let checker = crate::checker(
            &d,
            &loaded,
            crate::check::Answers {
                consts: &values,
                keyed: &keyed,
            },
            build,
            &ids,
            None,
        );
        Ok(checker.finish_const(*c).map(|a| Shared(Arc::new(a))))
    }
}

/// `const_at(scope, build, tops, at)`: the value of the program's constant expression at `at`
/// (`consts::const_at`), read inside the runs working out `running`.
pub struct ConstAt;
impl Query for ConstAt {
    type Key = (
        Scope,
        Build,
        bool,
        Vec<crate::consts::Key>,
        cpl_next_base::ids::SourceId,
    );
    type Value = crate::consts::Value;
    const NAME: &'static str = "const_at";
    fn compute(
        db: &Db,
        (scope, build, tops, running, at): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        crate::consts::const_at(db, scope, build, *tops, running, at)
    }
}

/// `run_top(run)`: a constant's run's top level, checked as one answer (`consts::run_top`).
pub(crate) struct RunTop;
impl Query for RunTop {
    type Key = crate::consts::RunKey;
    type Value = Shared<crate::check::BodyAnswer>;
    const NAME: &'static str = "run_top";
    fn compute(db: &Db, run: &Self::Key) -> Result<Self::Value, DbError> {
        Ok(Shared(Arc::new(crate::consts::run_top(db, run)?)))
    }
}

/// `marked_run_top(run)`: a constant's run's top level lowered and marked
/// (`consts::marked_run_top`).
pub(crate) struct MarkedRunTop;
impl Query for MarkedRunTop {
    type Key = crate::consts::RunKey;
    type Value = Shared<crate::lower::Lowered>;
    const NAME: &'static str = "marked_run_top";
    fn compute(db: &Db, run: &Self::Key) -> Result<Self::Value, DbError> {
        Ok(Shared(Arc::new(crate::consts::marked_run_top(db, run)?)))
    }
}

/// `const_batch(scope, build, tops)`: the constants and domain ends that read only each other,
/// worked out by one run (`consts::const_batch`).
pub struct ConstBatch;
impl Query for ConstBatch {
    type Key = (Scope, Build, bool);
    type Value = Arc<std::collections::BTreeMap<crate::consts::Key, crate::consts::Value>>;
    const NAME: &'static str = "const_batch";
    fn compute(db: &Db, (scope, build, tops): &Self::Key) -> Result<Self::Value, DbError> {
        Ok(Arc::new(crate::consts::const_batch(
            db, scope, build, *tops,
        )?))
    }
}

/// `const_reads(scope, key)`: the constants the one at `key` reads by name, at any depth
/// (`consts::const_reads`); a cycle of them grows from none.
pub struct ConstReads;
impl Query for ConstReads {
    type Key = (Scope, crate::consts::Key);
    type Value = Arc<std::collections::BTreeSet<crate::consts::Key>>;
    const NAME: &'static str = "const_reads";
    fn compute(db: &Db, (scope, key): &Self::Key) -> Result<Self::Value, DbError> {
        Ok(Arc::new(crate::consts::const_reads(db, scope, key)?))
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(Arc::default())
    }
}

/// An answer a check reads. A key's missing input is answered `None` and said by the check
/// that reads the same input. An error the answer holds, a cycle through a query that may not
/// read itself, fails the reading query too (`Db::get`), so the check reads it as none.
fn answered<T: Default>(got: Result<T, DbError>) -> T {
    got.unwrap_or_default()
}

/// `ret(scope, f)`: the result the body of `-> _` fn `f` fixes (R02.9.3), from a check of that
/// body alone (structure.md change 1b), so a caller's answer does not depend on which bodies were
/// checked before it. A cycle of them is the cycle error at each, which a check reads as the
/// result as declared; `ret_cycle` says the program's error (R02.9.7).
pub struct Ret;
impl Query for Ret {
    type Key = (Scope, Build, cpl_next_ty::ty::FnId);
    type Value = Option<cpl_next_ty::ty::Ty>;
    const NAME: &'static str = "ret";
    fn compute(db: &Db, (scope, build, f): &Self::Key) -> Result<Self::Value, DbError> {
        let (d, loaded) = match scope {
            Scope::Program(root) => (db.get::<Declared>(root)?.0, crate::front::load(db, root)),
            Scope::Std => (db.get::<StdDeclared>(&())?.0, crate::front::load_std(db)),
        };
        let build = build.clone();
        let keyed = DbKeyed::alone(db, scope.clone(), &build);
        let values = keyed.values();
        let ids = crate::check::Ids::default();
        let checker = crate::checker(
            &d,
            &loaded,
            crate::check::Answers {
                consts: &values,
                keyed: &keyed,
            },
            build,
            &ids,
            None,
        );
        Ok(checker.finish_ret(*f))
    }
}

/// `per_instance(scope, build, f)`: whether fn `f`'s body walks a type parameter's fields, so
/// each concrete call of it checks its own instance (R08.2.13). Only a body that calls `fields`
/// is checked for it, alone and without asking for its calls' instances.
pub struct PerInstance;
impl Query for PerInstance {
    type Key = (Scope, Build, cpl_next_ty::ty::FnId);
    type Value = bool;
    const NAME: &'static str = "per_instance";
    fn compute(db: &Db, (scope, build, f): &Self::Key) -> Result<Self::Value, DbError> {
        let d = declared(db, scope)?;
        let loaded = loaded(db, scope);
        if !crate::check::walks_fields(&*d, &*d, &*d, &loaded, *f) {
            return Ok(false);
        }
        // Whether a body walks a type parameter's fields reads no top-level value's type, and
        // the top level asks it, so it reads none: `global` would read the top level back.
        fresh_inside(db, scope, build, false, |c| c.finish_walks(*f))
    }
}

/// `body(scope, build, tops, f)`: fn `f`'s own body checked alone (structure.md change 1b), so
/// link reads the same answer whichever bodies were checked before it. `tops` says whether it
/// reads the program's top-level values (`global`); a constant's run reads them only where the
/// check asking for it does.
pub struct Body;
impl Query for Body {
    type Key = (Scope, Build, bool, cpl_next_ty::ty::FnId);
    type Value = Option<Shared<crate::check::BodyAnswer>>;
    const NAME: &'static str = "body";
    fn compute(db: &Db, (scope, build, tops, f): &Self::Key) -> Result<Self::Value, DbError> {
        let a = fresh_inside(db, scope, build, *tops, |c| c.finish_body(*f))?;
        Ok(a.map(|a| Shared(Arc::new(a))))
    }
}

/// `uses(scope, f)`: fn `f`'s own body checked alone, as `requires` reads it: its own open
/// `@reject` requirements and its generic calls.
pub struct Uses;
impl Query for Uses {
    type Key = (Scope, Build, bool, cpl_next_ty::ty::FnId);
    type Value = Option<Shared<crate::check::Uses>>;
    const NAME: &'static str = "uses";
    fn compute(db: &Db, (scope, build, tops, f): &Self::Key) -> Result<Self::Value, DbError> {
        // The `body` answer at the same `tops`, so a body is checked once for both.
        let build = build.clone();
        let a = db
            .get::<Body>(&(scope.clone(), build, *tops, *f))?
            .map(|s| s.0);
        let d = declared(db, scope)?;
        let hole = |g| cpl_next_decls::views::FnFacts::ret_hole(&*d, g);
        let uses = |a: Arc<crate::check::BodyAnswer>| crate::check::Uses::of(*f, &a, &*d, &hole);
        Ok(a.map(|a| Shared(Arc::new(uses(a)))))
    }
}

/// `requires(scope, f)`: what `f`'s callers decide of the `@reject`ed defaults it takes, its
/// callees' still open at its type parameters included (R06.4.17). The fns of a call cycle
/// settle together, as the least fixpoint from none.
pub struct Requires;
impl Query for Requires {
    type Key = (Scope, Build, bool, cpl_next_ty::ty::FnId);
    type Value = Shared<crate::check::Inherited>;
    const NAME: &'static str = "requires";
    fn compute(db: &Db, key: &Self::Key) -> Result<Self::Value, DbError> {
        let Some(uses) = db.get::<Uses>(key)? else {
            return Ok(Shared(Arc::default()));
        };
        let callee = |g| {
            let got = db.get::<Requires>(&(key.0.clone(), key.1.clone(), key.2, g));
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
    type Key = (Scope, Build, bool, cpl_next_ty::ty::FnId);
    type Value = Option<cpl_next_decls::diag::Msg>;
    const NAME: &'static str = "ret_cycle";
    fn compute(db: &Db, (scope, build, tops, f): &Self::Key) -> Result<Self::Value, DbError> {
        let uses =
            |g| answered(db.get::<Uses>(&(scope.clone(), build.clone(), *tops, g))).map(|s| s.0);
        Ok(crate::check::ret_cycle(*f, &uses))
    }
}

/// `growing(scope)`: the E0319 errors of each fn of `scope` (R08.2.10), each fn's own first
/// growing calls of the cycles the scope's bodies make; std's fns are std's scope's to say.
pub struct Growing;
impl Query for Growing {
    type Key = (Scope, Build, bool);
    type Value =
        Shared<std::collections::BTreeMap<cpl_next_ty::ty::FnId, Vec<cpl_next_decls::diag::Msg>>>;
    const NAME: &'static str = "growing";
    fn compute(db: &Db, (scope, build, tops): &Self::Key) -> Result<Self::Value, DbError> {
        let uses =
            |g| answered(db.get::<Uses>(&(scope.clone(), build.clone(), *tops, g))).map(|s| s.0);
        let d = declared(db, scope)?;
        let roots: Vec<_> = match scope {
            Scope::Std => d.fns.ids().collect(),
            Scope::Program(_) => {
                let std = db.get::<StdDeclared>(&())?.0;
                let of_std: std::collections::BTreeSet<_> = std.fns.ids().collect();
                (d.fns.ids()).filter(|g| !of_std.contains(g)).collect()
            }
        };
        Ok(Shared(Arc::new(crate::check::growing(&roots, &uses))))
    }
}

/// `item_lends(scope, build, tops)`: the lend errors of each body of `scope` that names no type
/// parameter, by fn (`None`: the top level), said before link (R7), and what each of its bodies
/// does to its callers' places, which a program's bodies read of std's.
pub struct ItemLends;
#[derive(Clone, PartialEq, Eq)]
pub struct ItemLendsOf {
    pub sums: cpl_next_own::Sums,
    pub errors:
        std::collections::BTreeMap<Option<cpl_next_ty::ty::FnId>, Vec<cpl_next_decls::diag::Msg>>,
}
impl Query for ItemLends {
    type Key = (Scope, Build, bool);
    type Value = Shared<ItemLendsOf>;
    const NAME: &'static str = "item_lends";
    fn compute(db: &Db, (scope, build, tops): &Self::Key) -> Result<Self::Value, DbError> {
        use cpl_next_ir::ir::FuncKey;
        let d = declared(db, scope)?;
        let mut groups: Vec<(Option<cpl_next_ty::ty::FnId>, Vec<cpl_next_ir::ir::Func<_>>)> =
            Vec::new();
        let marked_fns = |s: &Scope, g| -> Result<Option<Vec<_>>, DbError> {
            let m = marked(db, &(s.clone(), build.clone(), *tops, g))?;
            Ok(m.map(|(group, _)| group.into_values().collect()))
        };
        // Std's bodies are its authors' to keep sound; a program's read what the std fns they
        // reach do to their places.
        let Scope::Program(root) = scope else {
            return Ok(Shared(Arc::new(ItemLendsOf {
                sums: Default::default(),
                errors: Default::default(),
            })));
        };
        let std = db.get::<StdDeclared>(&())?.0;
        let of_std: std::collections::BTreeSet<_> = std.fns.ids().collect();
        let top = db.get::<MarkedTop>(&(root.clone(), build.clone()))?;
        let globals = top.0.globals.clone();
        groups.push((None, top.0.funcs.clone()));
        for g in d.fns.ids().filter(|g| !of_std.contains(g)) {
            groups.extend(marked_fns(scope, g)?.map(|l| (Some(g), l)));
        }
        let mine = groups.len();
        let mut seen = std::collections::BTreeSet::new();
        let mut at = 0;
        while at < groups.len() {
            let fs: Vec<_> = groups[at].1.iter().collect();
            at += 1;
            for g in cpl_next_own::fns_called(&fs) {
                if of_std.contains(&g) && seen.insert(g) {
                    groups.extend(marked_fns(&Scope::Std, g)?.map(|l| (Some(g), l)));
                }
            }
        }
        let mut owner: std::collections::HashMap<FuncKey, Option<cpl_next_ty::ty::FnId>> =
            Default::default();
        for (g, l) in &groups {
            for f in l {
                owner.entry(f.key.clone()).or_insert(*g);
            }
        }
        let (prog, reached) = groups.split_at(mine);
        let view = crate::inputs::OwnView(&*d);
        // Std's bodies name std's globals, so they are walked against those, and say to the
        // program only what they do to the places it passes them.
        let std_globals = global_decls(&read_globals(db, &Scope::Std, build, *tops)?);
        let none = cpl_next_own::Sums::default();
        let (of_std, mut said) = cpl_next_own::item_lends(
            &view,
            &none,
            reached.iter().flat_map(|(_, l)| l).collect(),
            &std_globals,
        );
        let outside = of_std.to_callers();
        let (sums, mine_said) = cpl_next_own::item_lends(
            &view,
            &outside,
            prog.iter().flat_map(|(_, l)| l).collect(),
            &globals,
        );
        said.extend(mine_said);
        let mut errors: std::collections::BTreeMap<_, Vec<_>> = Default::default();
        for (k, m) in said {
            errors
                .entry(owner.get(&k).copied().flatten())
                .or_default()
                .push(m);
        }
        Ok(Shared(Arc::new(ItemLendsOf { sums, errors })))
    }
}

/// `expansive(scope, f)`: the E0319 errors of `f`'s calls that are a growing cycle's first.
pub struct Expansive;
impl Query for Expansive {
    type Key = (Scope, Build, bool, cpl_next_ty::ty::FnId);
    type Value = Vec<cpl_next_decls::diag::Msg>;
    const NAME: &'static str = "expansive";
    fn compute(db: &Db, (scope, build, tops, f): &Self::Key) -> Result<Self::Value, DbError> {
        let all = db.get::<Growing>(&(scope.clone(), build.clone(), *tops))?;
        Ok(all.0.get(f).cloned().unwrap_or_default())
    }
}

/// The instance of a fn walking a type parameter's fields (R08.2.13) at its type arguments,
/// checked alone, reached through the instances `chain` names (`finish_instance`).
pub struct Instance;
impl Query for Instance {
    type Key = (
        Scope,
        Build,
        bool,
        crate::check::BodyKey,
        Vec<cpl_next_ty::ty::Ty>,
    );
    type Value = Shared<crate::check::InstanceAnswer>;
    const NAME: &'static str = "instance";
    fn compute(
        db: &Db,
        (scope, build, tops, k, targs): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let a = fresh_inside(db, scope, build, *tops, |c| c.finish_instance(k, targs))?;
        Ok(Shared(Arc::new(a)))
    }
}

/// `lends(scope, build, tops, f)`: what fn `f` lends its callers ([`own::LendSig`]),
/// from its own body lowered and marked against what each fn it calls lends. A recursive cycle
/// settles as the least fixpoint from no marks. `tops` says whether the body read the program's
/// top-level values (`global`); the globals are then as the top level's marks left them.
pub struct Lends;
impl Query for Lends {
    type Key = (Scope, Build, bool, cpl_next_ty::ty::FnId);
    type Value = Option<crate::own::LendSig>;
    const NAME: &'static str = "lends";
    fn compute(db: &Db, key: &Self::Key) -> Result<Self::Value, DbError> {
        Ok(marked(db, key)?.and_then(|(_, mut sigs)| sigs.remove(&key.3)))
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(None)
    }
}

type MarkedGroup = (
    std::collections::HashMap<cpl_next_ir::ir::FuncKey, cpl_next_ir::ir::Func<cpl_next_ty::ty::Ty>>,
    std::collections::HashMap<cpl_next_ty::ty::FnId, crate::own::LendSig>,
);

/// Fn `f`'s group lowered and marked against what each fn it calls lends, with the marks.
fn marked(
    db: &Db,
    (scope, build, tops, f): &(Scope, Build, bool, cpl_next_ty::ty::FnId),
) -> Result<Option<MarkedGroup>, DbError> {
    let d = declared(db, scope)?;
    let Some(low) = db.get::<Lowered>(&(scope.clone(), build.clone(), *tops, *f))? else {
        return Ok(None);
    };
    let read = read_globals(db, scope, build, *tops)?;
    let tys: Vec<cpl_next_ty::ty::Ty> = read.iter().map(|g| g.ty.clone()).collect();
    let marked = match (scope, tops) {
        (Scope::Program(root), true) => db.get::<MarkedGlobals>(&(root.clone(), build.clone()))?,
        _ => None,
    };
    let mut globals = marked.unwrap_or(tys);
    let mutable: Vec<bool> = read.iter().map(|g| g.mutable).collect();
    let mut group = (low.0.funcs.iter().cloned())
        .map(|f| (f.key.clone(), f))
        .collect();
    let lends = DbLends {
        db,
        scope: scope.clone(),
        build: build.clone(),
        tops: *tops,
    };
    let sigs = crate::lend_marks(&*d, &mut group, &mut globals, &mutable, &lends);
    Ok(Some((group, sigs)))
}

/// `lowered(scope, build, tops, f)`: fn `f`'s body lowered from its own `body` answer alone, as
/// generic IR not marked yet: its fn, the lambdas it makes and lowering's errors (structure.md
/// S3: lower is a fn of one answer).
pub struct Lowered;
impl Query for Lowered {
    type Key = (Scope, Build, bool, cpl_next_ty::ty::FnId);
    type Value = Option<Shared<crate::lower::Lowered>>;
    const NAME: &'static str = "lowered";
    fn compute(db: &Db, (scope, build, tops, f): &Self::Key) -> Result<Self::Value, DbError> {
        let Some(a) = db.get::<Body>(&(scope.clone(), build.clone(), *tops, *f))? else {
            return Ok(None);
        };
        let a = a.0;
        let key = cpl_next_ir::ir::FuncKey::Decl(*f);
        let lambdas = a.lambdas.iter().cloned().collect();
        let low = lower_in(db, scope, build, *tops, &lambdas, |v| {
            crate::lower::lower_copy(v, key, *f, &a.typed)
        })?;
        Ok(Some(Shared(Arc::new(low))))
    }
}

/// `lowered_instance(..)`: the copy an `instance` answer made, lowered from that answer alone;
/// `None` where it made none (another call made the copy first, or it grows).
pub struct LoweredInstance;
impl Query for LoweredInstance {
    type Key = <Instance as Query>::Key;
    type Value = Option<Shared<crate::lower::Lowered>>;
    const NAME: &'static str = "lowered_instance";
    fn compute(db: &Db, key: &Self::Key) -> Result<Self::Value, DbError> {
        let a = db.get::<Instance>(key)?.0;
        let (scope, build, tops, k, _) = key;
        let d = declared(db, scope)?;
        let (Some(c), Some(tf), Some(g)) = (a.copy, &a.typed, k.fn_id(&*d)) else {
            return Ok(None);
        };
        let lambdas = a.lambdas.iter().cloned().collect();
        let k = cpl_next_ir::ir::FuncKey::Ctx(g, c);
        let low = lower_in(db, scope, build, *tops, &lambdas, |v| {
            crate::lower::lower_copy(v, k, g, tf)
        })?;
        Ok(Some(Shared(Arc::new(low))))
    }
}

/// `lowered_const(scope, c)`: library const `c`'s initializer lowered from its `const_value`
/// answer alone, to run before main into the const's global.
pub struct LoweredConst;
impl Query for LoweredConst {
    type Key = (Scope, Build, cpl_next_base::ids::ItemNo);
    type Value = Option<Shared<crate::lower::Lowered>>;
    const NAME: &'static str = "lowered_const";
    fn compute(db: &Db, (scope, build, c): &Self::Key) -> Result<Self::Value, DbError> {
        let Some(a) = db.get::<ConstValue>(&(scope.clone(), build.clone(), *c))? else {
            return Ok(None);
        };
        let a = a.0;
        let build = build.clone();
        // A library const is checked alone, reading no top-level value (`const_value`).
        let low = lower_in(db, scope, &build, false, &a.lambdas, |v| {
            crate::lower::lower_const(v, *c, &a.row, &a.typed)
        })?;
        Ok(Some(Shared(Arc::new(low))))
    }
}

/// The globals a check of `scope` reads, by global: each top-level value as `global` answers
/// it where the check reads the top level (`tops`), else as written, its type not known.
/// `read`'s globals as a body's walk reads them: each one's type and its binding's facts.
fn global_decls(
    read: &[crate::check::Local],
) -> Vec<cpl_next_ir::ir::GlobalDecl<cpl_next_ty::ty::Ty>> {
    (read.iter())
        .map(|g| cpl_next_ir::ir::GlobalDecl {
            ty: g.ty.clone(),
            row: cpl_next_ir::ir::GlobalRow {
                name: g.name.clone(),
                top: g.top,
                mutable: g.mutable,
                temp: g.temp,
                binds: g.binds,
            },
        })
        .collect()
}

fn read_globals(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
) -> Result<Vec<crate::check::Local>, DbError> {
    let d = declared(db, scope)?;
    let program = cpl_next_decls::views::TopLevel::top_values(&*d, d.program);
    let mut out = Vec::new();
    for t in program {
        let read = match (scope, tops) {
            (Scope::Program(root), true) => {
                db.get::<Global>(&(root.clone(), build.clone(), t.id))?
            }
            _ => None,
        };
        out.push(read.unwrap_or_else(|| crate::check::top_global(&d.syms, t)));
    }
    Ok(out)
}

/// What `lower` makes of one answer of `scope`: lowered against the globals as that answer read
/// them (`tops`) and the lambdas it checked.
fn lower_in(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
    lambdas: &std::collections::HashMap<cpl_next_ty::ty::LambdaId, crate::check::LambdaInfo>,
    lower: impl FnOnce(&crate::lower::ItemIn) -> crate::lower::Lowered,
) -> Result<crate::lower::Lowered, DbError> {
    let globals = &read_globals(db, scope, build, tops)?[..];
    let d = declared(db, scope)?;
    let loaded = loaded(db, scope);
    let tys: Vec<cpl_next_ty::ty::Ty> = globals.iter().map(|g| g.ty.clone()).collect();
    let checked = |g| crate::check::has_body(&*d, g);
    let v = crate::lower::ItemIn {
        items: &*d,
        facts: &*d,
        lines: &loaded,
        globals: &tys,
        rows: globals,
        checked: &checked,
        lambdas,
        checks: build.checks,
    };
    Ok(lower(&v))
}

/// `lowered_top(root, build)`: the program's top level lowered, unmarked.
pub struct LoweredTop;
impl Query for LoweredTop {
    type Key = (FileId, Build);
    type Value = Shared<crate::lower::Lowered>;
    const NAME: &'static str = "lowered_top";
    fn compute(db: &Db, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        let d = db.get::<Declared>(root)?.0;
        let loaded = crate::front::load(db, root);
        let t = db.get::<Top>(&(root.clone(), build.clone()))?.0;
        let keyed = DbKeyed::program(db, root, build);
        let values = keyed.values();
        Ok(Shared(Arc::new(crate::lower::lower(
            &*d,
            &t,
            build.checks,
            &values,
            &loaded,
        ))))
    }
}

/// The program's top level lowered and marked lent where it lends ([`crate::mark_top`]).
fn marked_top(db: &Db, root: &FileId, build: &Build) -> Result<crate::lower::Lowered, DbError> {
    let d = db.get::<Declared>(root)?.0;
    let mut top = (*db.get::<LoweredTop>(&(root.clone(), build.clone()))?.0).clone();
    crate::mark_top(&*d, &mut top, &DbKeyed::program(db, root, build).lends());
    Ok(top)
}

/// `marked_globals(root, build)`: the globals' types as the program's top level, lowered and
/// marked, leaves them, for a body that reads them. It settles with the `lends` of the fns
/// the top level calls, from no marks; a value compared by structure, so the settling ends.
pub struct MarkedGlobals;
impl Query for MarkedGlobals {
    type Key = (FileId, Build);
    type Value = Option<Vec<cpl_next_ty::ty::Ty>>;
    const NAME: &'static str = "marked_globals";
    fn compute(db: &Db, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        let top = marked_top(db, root, build)?;
        Ok(Some(top.globals.iter().map(|g| g.ty.clone()).collect()))
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(None)
    }
}

/// `marked_top(root, build)`: the top level lowered and marked, against the settled lends.
pub struct MarkedTop;
impl Query for MarkedTop {
    type Key = (FileId, Build);
    type Value = Shared<crate::lower::Lowered>;
    const NAME: &'static str = "marked_top";
    fn compute(db: &Db, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        Ok(Shared(Arc::new(marked_top(db, root, build)?)))
    }
}

/// What each fn lends, as the `lends` answers of one scope and build say.
pub(crate) struct DbLends<'a> {
    db: &'a Db,
    scope: Scope,
    build: Build,
    tops: bool,
}
impl crate::own::LendSigs for DbLends<'_> {
    fn sig(&self, f: cpl_next_ty::ty::FnId) -> Option<crate::own::LendSig> {
        let key = (self.scope.clone(), self.build.clone(), self.tops, f);
        answered(self.db.get::<Lends>(&key))
    }
}

/// `copy(scope, build, tops, ask)`: the context copy `ask` names checked alone. A copy's frames
/// are expressions of the body that asks for it, so its key is the ask.
pub struct CopyBody;
impl Query for CopyBody {
    type Key = (Scope, Build, bool, crate::check::CopyAsk);
    type Value = Shared<crate::check::BodyAnswer>;
    const NAME: &'static str = "copy";
    fn compute(db: &Db, (scope, build, tops, ask): &Self::Key) -> Result<Self::Value, DbError> {
        let a = fresh_inside(db, scope, build, *tops, |c| c.finish_copy(ask))?;
        Ok(Shared(Arc::new(a)))
    }
}

/// `lowered_copy(..)`: the context copy `ask` names lowered from its `copy` answer alone.
pub struct LoweredCopy;
impl Query for LoweredCopy {
    type Key = <CopyBody as Query>::Key;
    type Value = Shared<crate::lower::Lowered>;
    const NAME: &'static str = "lowered_copy";
    fn compute(db: &Db, key: &Self::Key) -> Result<Self::Value, DbError> {
        let a = db.get::<CopyBody>(key)?.0;
        let (scope, build, tops, ask) = key;
        let (g, c) = ask.copy();
        let lambdas = a.lambdas.iter().cloned().collect();
        let k = cpl_next_ir::ir::FuncKey::Ctx(g, c);
        let low = lower_in(db, scope, build, *tops, &lambdas, |v| {
            crate::lower::lower_copy(v, k, g, &a.typed)
        })?;
        Ok(Shared(Arc::new(low)))
    }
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
    let d = declared(db, scope)?;
    let (loaded, mut keyed) = match scope {
        Scope::Program(root) => (
            crate::front::load(db, root),
            DbKeyed::program(db, root, build),
        ),
        Scope::Std => (crate::front::load_std(db), DbKeyed::std(db, build)),
    };
    keyed.tops &= tops;
    let values = keyed.values();
    let ids = crate::check::Ids::default();
    let checker = crate::checker(
        &d,
        &loaded,
        crate::check::Answers {
            consts: &values,
            keyed: &keyed,
        },
        build.clone(),
        &ids,
        None,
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
    /// The build the instances and walks it asks for are checked under.
    build: Build,
}
impl<'a> DbKeyed<'a> {
    pub(crate) fn program(db: &'a Db, root: &FileId, build: &Build) -> Self {
        let (scope, tops, build) = (Scope::Program(root.clone()), true, build.clone());
        DbKeyed {
            db,
            scope,
            tops,
            build,
        }
    }
    pub(crate) fn std(db: &'a Db, build: &Build) -> Self {
        DbKeyed::alone(db, Scope::Std, build)
    }
    /// The answers of `scope` under `build`, reading top-level values when `tops`.
    pub(crate) fn scoped(db: &'a Db, scope: Scope, build: &Build, tops: bool) -> Self {
        DbKeyed {
            tops,
            ..DbKeyed::alone(db, scope, build)
        }
    }
    /// The constant values a check with these answers reads.
    pub(crate) fn values(&self) -> crate::consts::Values<'a> {
        crate::consts::Values {
            db: self.db,
            scope: self.scope.clone(),
            build: self.build.clone(),
            tops: self.tops,
            within: crate::consts::Within::default(),
        }
    }
    fn alone(db: &'a Db, scope: Scope, build: &Build) -> Self {
        let (tops, build) = (false, build.clone());
        DbKeyed {
            db,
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
    pub(crate) fn top_of(
        &self,
        root: &FileId,
    ) -> Result<(Arc<crate::check::BodyAnswer>, Arc<crate::lower::Lowered>), DbError> {
        let key = (root.clone(), self.build.clone());
        Ok((
            self.db.get::<Top>(&key)?.0,
            self.db.get::<MarkedTop>(&key)?.0,
        ))
    }
    /// Library const `c`'s answer (`const_value`).
    pub(crate) fn const_answer(
        &self,
        c: cpl_next_base::ids::ItemNo,
    ) -> Option<Arc<crate::check::ConstAnswer>> {
        let got = self
            .db
            .get::<ConstValue>(&(self.scope.clone(), self.build.clone(), c));
        answered(got).map(|s| s.0)
    }
    /// Fn `f`'s body under `build`, read as this check reads the top level (`body`).
    pub(crate) fn body_answer(
        &self,
        build: &Build,
        f: cpl_next_ty::ty::FnId,
    ) -> Option<Arc<crate::check::BodyAnswer>> {
        let key = (self.scope.clone(), build.clone(), self.tops, f);
        answered(self.db.get::<Body>(&key)).map(|s| s.0)
    }
    /// Fn `f`'s body under `build` lowered alone (`lowered`).
    pub(crate) fn lowered_answer(
        &self,
        build: &Build,
        f: cpl_next_ty::ty::FnId,
    ) -> Option<Arc<crate::lower::Lowered>> {
        let key = (self.scope.clone(), build.clone(), self.tops, f);
        answered(self.db.get::<Lowered>(&key)).map(|s| s.0)
    }
    /// The copy the instance of `k` at `targs` made, lowered alone (`lowered_instance`).
    pub(crate) fn lowered_instance(
        &self,
        build: &Build,
        k: &crate::check::BodyKey,
        targs: &[cpl_next_ty::ty::Ty],
    ) -> Option<Arc<crate::lower::Lowered>> {
        let (scope, tops) = (self.scope.clone(), self.tops);
        let key = (scope, build.clone(), tops, k.clone(), targs.to_vec());
        answered(self.db.get::<LoweredInstance>(&key)).map(|s| s.0)
    }
    /// Library const `c`'s initializer lowered alone (`lowered_const`).
    pub(crate) fn lowered_const(
        &self,
        c: cpl_next_base::ids::ItemNo,
    ) -> Option<Arc<crate::lower::Lowered>> {
        let got = self
            .db
            .get::<LoweredConst>(&(self.scope.clone(), self.build.clone(), c));
        answered(got).map(|s| s.0)
    }
    /// The context copy `ask` under `build`, checked alone from its ask.
    pub(crate) fn copy_answer(
        &self,
        build: &Build,
        ask: &crate::check::CopyAsk,
    ) -> Option<Arc<crate::check::BodyAnswer>> {
        let key = (self.scope.clone(), build.clone(), self.tops, ask.clone());
        self.db.get::<CopyBody>(&key).ok().map(|s| s.0)
    }
    /// The context copy `ask` under `build`, lowered alone (`lowered_copy`).
    pub(crate) fn lowered_copy(
        &self,
        build: &Build,
        ask: &crate::check::CopyAsk,
    ) -> Option<Arc<crate::lower::Lowered>> {
        let key = (self.scope.clone(), build.clone(), self.tops, ask.clone());
        self.db.get::<LoweredCopy>(&key).ok().map(|s| s.0)
    }
    /// The instance of `k` at `targs` under `build` (`instance`).
    pub(crate) fn instance_answer(
        &self,
        build: &Build,
        k: &crate::check::BodyKey,
        targs: &[cpl_next_ty::ty::Ty],
    ) -> Option<Arc<crate::check::InstanceAnswer>> {
        let (scope, tops) = (self.scope.clone(), self.tops);
        let key = (scope, build.clone(), tops, k.clone(), targs.to_vec());
        self.db.get::<Instance>(&key).ok().map(|s| s.0)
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
    fn per_instance(&self, f: cpl_next_ty::ty::FnId) -> bool {
        let key = (self.scope.clone(), self.build.clone(), f);
        self.db.get::<PerInstance>(&key).unwrap_or(false)
    }
    fn expansive(&self, f: cpl_next_ty::ty::FnId) -> Vec<cpl_next_decls::diag::Msg> {
        let got = self
            .db
            .get::<Expansive>(&(self.scope.clone(), self.build.clone(), self.tops, f));
        got.unwrap_or_default()
    }
    fn ret(&self, f: cpl_next_ty::ty::FnId) -> Option<cpl_next_ty::ty::Ty> {
        let key = (self.scope.clone(), self.build.clone(), f);
        match self.db.read_cycle::<Ret>(&key) {
            Ok(t) => t,
            // A cycle of `-> _` fns: each reads its result as declared, and `ret_cycle` says
            // the error (R02.9.7).
            Err(DbError::Cycle { .. }) => None,
            Err(_) => answered(self.db.get::<Ret>(&key)),
        }
    }
    fn inherited(
        &self,
        f: cpl_next_ty::ty::FnId,
    ) -> Option<std::sync::Arc<crate::check::Inherited>> {
        let got = self
            .db
            .get::<Requires>(&(self.scope.clone(), self.build.clone(), self.tops, f));
        got.ok().map(|s| s.0)
    }
    fn ret_cycle(&self, f: cpl_next_ty::ty::FnId) -> Option<cpl_next_decls::diag::Msg> {
        let got = self
            .db
            .get::<RetCycle>(&(self.scope.clone(), self.build.clone(), self.tops, f));
        answered(got)
    }
    fn global(&self, t: cpl_next_ty::ty::TopValueId) -> Option<crate::check::Local> {
        let Scope::Program(root) = &self.scope else {
            return None;
        };
        let asked = self.tops.then(|| {
            self.db
                .get::<Global>(&(root.clone(), self.build.clone(), t))
        });
        answered(asked?)
    }
}

/// `global(root, id)`: the global the program's top-level value `id` binds and its type. A body
/// checked on its own reads a top-level value through this (structure.md change 1b), so its
/// answer does not depend on which bodies were checked before it.
pub struct Global;
impl Query for Global {
    type Key = (FileId, Build, cpl_next_ty::ty::TopValueId);
    type Value = Option<crate::check::Local>;
    const NAME: &'static str = "global";
    fn compute(db: &Db, (root, build, id): &Self::Key) -> Result<Self::Value, DbError> {
        let tops = db.get::<Tops>(&(root.clone(), build.clone()))?;
        Ok(tops.iter().find(|t| t.0 == *id).map(|t| t.1.clone()))
    }
}
