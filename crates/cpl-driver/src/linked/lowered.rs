//! Lowering's queries: each fn, const and top-level body lowered from its checked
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
        let Some(a) = db.get::<Body>(&(scope.clone(), build.typing(), *tops, *f))? else {
            return Ok(None);
        };
        let a = a.0;
        let key = cpl_ir::ir::FuncKey::Decl(*f);
        let lambdas = a.lambdas.iter().cloned().collect();
        let low = lower_in(db, scope, true, Default::default(), &lambdas, |v| {
            crate::lower::lower_copy(v, key, *f, &a.typed)
        })?;
        Ok(Some(Shared(Arc::new(low))))
    }
}

/// `reads_top(scope, build, f)`: whether fn `f`'s body, lowered without the top level, reads a
/// value the top level binds. One that reads none is checked, lowered and linked once for a
/// program and its constants' runs (`fn_key`).
pub struct ReadsTop;
impl Query for ReadsTop {
    type Key = (Scope, Build, cpl_ty::ty::FnId);
    type Value = bool;
    const NAME: &'static str = "reads_top";
    const STAGE: Topic = Topic::Lower;
    fn compute(
        db: &Computing<Self>,
        (scope, build, f): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        use cpl_items::views::{Bodies, DomFacts, Items, TypeTables};
        use cpl_syntax::ast::AstNode;
        let d = crate::db_items::DbItems::new(db, scope);
        // Rechecking a lending cycle can revisit a function removed by an edit.
        if !d.declares(*f) {
            return Ok(false);
        }
        let bodies = crate::check_cx::DbBodies::new(db, scope);
        // What the check loads by key where it reads the top level (`load_tops`).
        let names = (bodies.item(&d.f(*f).item).into_iter())
            .flat_map(|i| i.syntax().tokens().collect::<Vec<_>>())
            .filter(|t| t.kind() == cpl_syntax::TokenKind::Ident)
            .any(|t| {
                let sym = cpl_items::sym::SymLookup::get(&d, t.text());
                // A top-level `domain` line's facts (its chars, ends) are the top level's too.
                sym.is_some_and(|s| d.top_value(s).is_some() || d.top_dom(s).is_some())
            });
        if names {
            return Ok(true);
        }
        let low = db.get::<Lowered>(&(scope.clone(), build.typing(), false, *f))?;
        Ok(low.is_some_and(|l| l.0.reads_top(&|c| d.fresh_name(c).is_some())))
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
        let Some(a) = db.get::<ConstValue>(&(scope.clone(), build.typing(), *c))? else {
            return Ok(None);
        };
        let a = a.0;
        // A library const is checked alone, reading no top-level value (`const_value`).
        let low = lower_in(db, scope, false, Default::default(), &a.lambdas, |v| {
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
    by_key: bool,
) -> Result<Vec<crate::check::Local>, DbError> {
    // A body checked by key names each top-level value as `Named::Top`, never by its global
    // (items.md I4c), so lowering it reads none and an added `let` lowers no body again.
    if by_key {
        return Ok(Vec::new());
    }
    let d = crate::db_items::DbItems::new(db, scope);
    let program = cpl_items::views::TopLevel::top_values(&d, d.program());
    Ok(program
        .iter()
        .map(|t| crate::check::top_global(&d, t))
        .collect())
}

/// What `lower` makes of one answer of `scope`: lowered against the globals as that answer read
/// them (`tops`) and the lambdas it checked, which `ItemIn` only looks up.
pub(super) fn lower_in(
    db: &Db,
    scope: &Scope,
    by_key: bool,
    keeps: cpl_base::build::Keeps,
    lambdas: &std::collections::BTreeMap<cpl_ty::ty::LambdaId, crate::check::LambdaInfo>,
    lower: impl FnOnce(&crate::lower::ItemIn) -> crate::lower::Lowered,
) -> Result<crate::lower::Lowered, DbError> {
    let globals = &read_globals(db, scope, by_key)?[..];
    let d = crate::db_items::DbItems::new(db, scope);
    let tys: Vec<cpl_ty::ty::Ty> = globals.iter().map(|g| g.ty.clone()).collect();
    let checked = |g| crate::check::has_body(&d, g);
    let v = crate::lower::ItemIn {
        items: &d,
        facts: &d,
        globals: &tys,
        rows: globals,
        checked: &checked,
        lambdas,
        keeps,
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
        let t = db.get::<Top>(&(root.clone(), build.typing()))?.0;
        let keyed = DbKeyed::program(db, root, build);
        let values = keyed.values();
        Ok(Shared(Arc::new(crate::lower::lower(
            &*d,
            &t,
            Default::default(),
            &values,
        ))))
    }
}

/// The program's top level lowered and marked lent where it lends ([`cpl_own::mark_top`]).
pub(super) fn marked_top(
    db: &Db,
    root: &FileId,
    build: &Build,
) -> Result<crate::lower::Lowered, DbError> {
    let d = db.get::<Declared>(root)?.0;
    let mut top = (*db.get::<LoweredTop>(&(root.clone(), build.typing()))?.0).clone();
    let view = crate::inputs::OwnView(&*d);
    let lends = DbKeyed::program(db, root, build).lends();
    crate::own::mark_top(&view, &mut top.funcs, &mut top.globals, &lends);
    Ok(top)
}

/// `marked_globals(root, build)`: the globals' types as the program's top level, lowered and
/// marked, leaves them, for a body that reads them. It settles with the `lends` of the fns
/// the top level calls, from no marks; a value compared by structure, so the settling ends.
pub struct MarkedGlobals;
impl Query for MarkedGlobals {
    type Key = (FileId, Build);
    type Value = Option<Shared<std::collections::BTreeMap<cpl_ty::ty::TopValueId, cpl_ty::ty::Ty>>>;
    const NAME: &'static str = "marked_globals";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        let top = marked_top(db, root, build)?;
        let by_key = top
            .globals
            .into_iter()
            .filter_map(|g| Some((g.row.binds?, g.ty)))
            .collect();
        Ok(Some(Shared(Arc::new(by_key))))
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(None)
    }
}

/// A body depends on the layout of just the top-level values it reads.
/// Settle with the top level when it calls back into the reading body.
struct MarkedValue;
impl Query for MarkedValue {
    type Key = (FileId, Build, cpl_ty::ty::TopValueId);
    type Value = Option<cpl_ty::ty::Ty>;
    const NAME: &'static str = "marked_value";
    const STAGE: Topic = Topic::Own;
    fn compute(
        db: &Computing<Self>,
        (root, build, id): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let marks = db.get::<MarkedGlobals>(&(root.clone(), build.clone()))?;
        Ok(marks.and_then(|m| m.0.get(id).cloned()))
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
    fn global(&self, id: cpl_ty::ty::TopValueId) -> Option<cpl_ty::ty::Ty> {
        let (Scope::Program(root), true) = (&self.scope, self.tops) else {
            return None;
        };
        let key = (root.clone(), self.build.clone(), id);
        answered(self.db, self.db.get::<MarkedValue>(&key))
    }

    fn sig(
        &self,
        f: cpl_ty::ty::FnId,
        shapes: &[Option<cpl_ty::ty::Ty>],
    ) -> Option<crate::own::LendSig> {
        let key = super::fn_key(self.db, &self.scope, &self.build, self.tops, f);
        answered(self.db, self.db.get::<Lends>(&(key, shapes.to_vec())))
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
        debug_assert!(
            *build == build.typing(),
            "a copy reads no judge or checks (W3)"
        );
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
        let (scope, build, tops, ask) = key;
        let a = db
            .get::<CopyBody>(&(scope.clone(), build.typing(), *tops, ask.clone()))?
            .0;
        let (g, c) = ask.copy();
        let lambdas = a.lambdas.iter().cloned().collect();
        let k = cpl_ir::ir::FuncKey::Ctx(g, c);
        let low = lower_in(
            db,
            scope,
            true,
            ask.checks().unwrap_or_default(),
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
