//! Lowering's queries: each fn, instance, const and top-level body lowered from its checked
//! answer, then marked with its lends (structure.md S3: lower is a fn of one answer).
use super::*;

/// `lowered(scope, build, tops, f)`: fn `f`'s body lowered from its own `body` answer alone, as
/// generic IR not marked yet: its fn, the lambdas it makes and lowering's errors (structure.md
/// S3: lower is a fn of one answer).
pub struct Lowered;
impl Query for Lowered {
    type Key = (Scope, Build, bool, cpl_ty::ty::FnId);
    type Value = Option<Shared<crate::lower::Lowered>>;
    const NAME: &'static str = "lowered";
    const STAGE: Topic = Topic::Lower;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, f): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let Some(a) = db.get::<Body>(&(scope.clone(), build.clone(), *tops, *f))? else {
            return Ok(None);
        };
        let a = a.0;
        let key = cpl_ir::ir::FuncKey::Decl(*f);
        let lambdas = a.lambdas.iter().cloned().collect();
        let low = lower_in(db, scope, build, *tops, build.checks, &lambdas, |v| {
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
    const STAGE: Topic = Topic::Lower;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let a = db.get::<Instance>(key)?.0;
        let (scope, build, tops, k, _) = key;
        let d = declared(db, scope)?;
        let (Some(c), Some(tf), Some(g)) = (a.copy, &a.typed, k.fn_id(&*d)) else {
            return Ok(None);
        };
        let lambdas = a.lambdas.iter().cloned().collect();
        let checks = k.checks.unwrap_or(build.checks);
        let k = cpl_ir::ir::FuncKey::Ctx(g, c);
        let low = lower_in(db, scope, build, *tops, checks, &lambdas, |v| {
            crate::lower::lower_copy(v, k, g, tf)
        })?;
        Ok(Some(Shared(Arc::new(low))))
    }
}

/// `lowered_const(scope, c)`: library const `c`'s initializer lowered from its `const_value`
/// answer alone, to run before main into the const's global.
pub struct LoweredConst;
impl Query for LoweredConst {
    type Key = (Scope, Build, cpl_base::ids::ItemNo);
    type Value = Option<Shared<crate::lower::Lowered>>;
    const NAME: &'static str = "lowered_const";
    const STAGE: Topic = Topic::Lower;
    fn compute(
        db: &Computing<Self>,
        (scope, build, c): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let Some(a) = db.get::<ConstValue>(&(scope.clone(), build.clone(), *c))? else {
            return Ok(None);
        };
        let a = a.0;
        let build = build.clone();
        // A library const is checked alone, reading no top-level value (`const_value`).
        let low = lower_in(db, scope, &build, false, build.checks, &a.lambdas, |v| {
            crate::lower::lower_const(v, *c, &a.row, &a.typed)
        })?;
        Ok(Some(Shared(Arc::new(low))))
    }
}

/// The globals a check of `scope` reads, by global: each top-level value as `global` answers
/// it where the check reads the top level (`tops`), else as written, its type not known.
pub(super) fn read_globals(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
) -> Result<Vec<crate::check::Local>, DbError> {
    let d = declared(db, scope)?;
    let program = cpl_items::views::TopLevel::top_values(&*d, d.program);
    let mut out = Vec::new();
    for t in program {
        let read = match (scope, tops) {
            (Scope::Program(root), true) => {
                db.get::<Global>(&(root.clone(), build.clone(), t.id))?
            }
            (Scope::Program(_), false) | (Scope::Std, _) => None,
        };
        out.push(read.unwrap_or_else(|| crate::check::top_global(&d.syms, t)));
    }
    Ok(out)
}

/// What `lower` makes of one answer of `scope`: lowered against the globals as that answer read
/// them (`tops`) and the lambdas it checked, which `ItemIn` only looks up.
pub(super) fn lower_in(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
    checks: cpl_base::build::Checks,
    lambdas: &std::collections::BTreeMap<cpl_ty::ty::LambdaId, crate::check::LambdaInfo>,
    lower: impl FnOnce(&crate::lower::ItemIn) -> crate::lower::Lowered,
) -> Result<crate::lower::Lowered, DbError> {
    let globals = &read_globals(db, scope, build, tops)?[..];
    let d = declared(db, scope)?;
    let bodies = crate::check_cx::DbBodies::new(db, scope);
    let tys: Vec<cpl_ty::ty::Ty> = globals.iter().map(|g| g.ty.clone()).collect();
    let checked = |g| crate::check::has_body(&*d, g);
    let v = crate::lower::ItemIn {
        items: &*d,
        facts: &*d,
        lines: &bodies,
        globals: &tys,
        rows: globals,
        checked: &checked,
        lambdas,
        checks,
    };
    Ok(lower(&v))
}

/// `lowered_top(root, build)`: the program's top level lowered, unmarked.
pub struct LoweredTop;
impl Query for LoweredTop {
    type Key = (FileId, Build);
    type Value = Shared<crate::lower::Lowered>;
    const NAME: &'static str = "lowered_top";
    const STAGE: Topic = Topic::Lower;
    fn compute(db: &Computing<Self>, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        let d = db.get::<Declared>(root)?.0;
        let lines = crate::check_cx::DbBodies::new(db, &Scope::Program(root.clone()));
        let t = db.get::<Top>(&(root.clone(), build.clone()))?.0;
        let keyed = DbKeyed::program(db, root, build);
        let values = keyed.values();
        Ok(Shared(Arc::new(crate::lower::lower(
            &*d,
            &t,
            build.checks,
            &values,
            &lines,
        ))))
    }
}

/// The program's top level lowered and marked lent where it lends ([`crate::mark_top`]).
pub(super) fn marked_top(
    db: &Db,
    root: &FileId,
    build: &Build,
) -> Result<crate::lower::Lowered, DbError> {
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
    type Value = Option<Vec<cpl_ty::ty::Ty>>;
    const NAME: &'static str = "marked_globals";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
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
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        Ok(Shared(Arc::new(marked_top(db, root, build)?)))
    }
}

/// What each fn lends, as the `lends` answers of one scope and build say.
pub(crate) struct DbLends<'a> {
    pub(super) db: &'a Db,
    pub(super) scope: Scope,
    pub(super) build: Build,
    pub(super) tops: bool,
}
impl crate::own::LendSigs for DbLends<'_> {
    fn sig(&self, f: cpl_ty::ty::FnId) -> Option<crate::own::LendSig> {
        let key = (self.scope.clone(), self.build.clone(), self.tops, f);
        answered(self.db, self.db.get::<Lends>(&key))
    }
}

/// `copy(scope, build, tops, ask)`: the context copy `ask` names checked alone. A copy's frames
/// are expressions of the body that asks for it, so its key is the ask.
pub struct CopyBody;
impl Query for CopyBody {
    type Key = (Scope, Build, bool, crate::check::CopyAsk);
    type Value = Shared<crate::check::BodyAnswer>;
    const NAME: &'static str = "copy";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, ask): &Self::Key,
    ) -> Result<Self::Value, DbError> {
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
    const STAGE: Topic = Topic::Lower;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let a = db.get::<CopyBody>(key)?.0;
        let (scope, build, tops, ask) = key;
        let (g, c) = ask.copy();
        let lambdas = a.lambdas.iter().cloned().collect();
        let k = cpl_ir::ir::FuncKey::Ctx(g, c);
        let low = lower_in(
            db,
            scope,
            build,
            *tops,
            ask.checks().unwrap_or(build.checks),
            &lambdas,
            |v| crate::lower::lower_copy(v, k, g, &a.typed),
        )?;
        Ok(Shared(Arc::new(low)))
    }
}

/// Every answer the lowering queries hold over `scope`, `{:#?}` by query and key text (two keys
/// can read alike, so then by answer): what `cargo xtask same-ir --stage generic` compares
/// across revisions. A database that built other programs holds theirs too; they are left out.
pub(crate) fn answers(db: &Db, scope: &Scope) -> String {
    let root = match scope {
        Scope::Program(root) => Some(root),
        Scope::Std => None,
    };
    let mut out = String::new();
    answers_of::<Lowered>(db, &mut out, |k| k.0 == *scope);
    answers_of::<LoweredInstance>(db, &mut out, |k| k.0 == *scope);
    answers_of::<LoweredConst>(db, &mut out, |k| k.0 == *scope);
    answers_of::<LoweredTop>(db, &mut out, |k| Some(&k.0) == root);
    answers_of::<LoweredCopy>(db, &mut out, |k| k.0 == *scope);
    out
}

fn answers_of<Q: Query>(db: &Db, out: &mut String, over: impl Fn(&Q::Key) -> bool)
where
    Q::Value: std::fmt::Debug,
{
    let mut shown: Vec<String> = (db.answers::<Q>().into_iter())
        .filter(|(key, _, _)| over(key))
        .map(|(_, key, value)| format!("{} {}\n{value:#?}\n", Q::NAME, key.text()))
        .collect();
    shown.sort();
    out.extend(shown);
}

/// `lowered` for every std fn, checked over std alone.
pub(crate) fn std_answers(db: &Db) -> String {
    let got = db.get::<StdDeclared>(&()).map(Some);
    let Some(d) = crate::answered::answered_or(db, got, None) else {
        return String::new();
    };
    let build = Build::program(None, Checks::CHECKED);
    for f in d.0.fns.ids() {
        let _ = db.get::<Lowered>(&(Scope::Std, build.clone(), false, f));
    }
    answers(db, &Scope::Std)
}
