//! The `const_value` query (`handbook/design/next/incremental.md`): a constant expression's
//! value, worked out by running it on the engine, the one evaluator. The checker asks through
//! `check::Consts`, so it holds no evaluator of its own.
use crate::linked::{self, DbKeyed, Scope};
use crate::{check, diag::Msg, lower};
use check::ConstError;
use cpl_base::build::Build;
use cpl_base::ids::{ItemId, SourceId};
use cpl_base::unbuilt::Unbuilt;
use cpl_db::db::{Db, DbError};
use cpl_diag::{codes, Code};
use cpl_engine::Stop;
use cpl_ir::ops::{Fault, Scalar};
use cpl_ir::prog::CTy;
use cpl_items::decls::Decls;
use cpl_items::views::Bodies;
use cpl_syntax::ast::{self as next, AstNode};
use cpl_syntax::TokenKind;
use std::collections::{BTreeMap, BTreeSet};

/// The values of the globals a run binds, or where it stopped.
type Globals = Result<Vec<Option<Scalar>>, Stop>;

/// The steps a constant may take (each fn entered and each jump taken back is one), the same
/// on every machine (R01.6.8).
pub(crate) const BUDGET: u64 = 10_000_000;

/// A constant expression: the item it is written in and where.
pub(crate) type Key = (ItemId, cpl_diag::Span);
pub(crate) type Value = Result<Option<Scalar>, ConstError>;

/// Where a check reads constant values from: alone, or inside the runs working out other
/// constants.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Within {
    /// The constants whose runs the check is inside, in order: an outer run decides each, so
    /// each reads as pending here, and so does one decided at run time.
    pub(crate) running: Vec<Key>,
    /// Inside the batch's run, where no constant has a value yet.
    pub(crate) batch: bool,
}

impl Within {
    /// Inside the run working out the constant at `key` too.
    fn and(&self, key: Key) -> Within {
        let mut running = self.running.clone();
        if let Err(i) = running.binary_search(&key) {
            running.insert(i, key);
        }
        Within {
            running,
            batch: false,
        }
    }
}

/// The constant values the checks of one scope read under one build, each its `const_at`
/// answer.
pub(crate) struct Values<'a> {
    pub(crate) db: &'a Db,
    pub(crate) scope: Scope,
    pub(crate) build: Build,
    pub(crate) tops: bool,
    pub(crate) within: Within,
}

impl cpl_items::decls::ConstInts for Values<'_> {
    fn int(&self, at: &SourceId) -> Option<i64> {
        match check::Consts::value(self, at.clone()).ok().flatten()? {
            Scalar::Int(k) => Some(k),
            Scalar::U64(_)
            | Scalar::I128(_)
            | Scalar::F64(_)
            | Scalar::Bool(_)
            | Scalar::Char(_) => None,
        }
    }
}

impl check::Consts for Values<'_> {
    fn value(&self, at: SourceId) -> Value {
        let running = &self.within.running;
        if self.within.batch || running.contains(&(at.item.clone(), at.span)) {
            return Err(ConstError::Pending);
        }
        let key = (
            self.scope.clone(),
            self.build.clone(),
            self.tops,
            running.clone(),
            at.clone(),
        );
        match self.db.get::<linked::ConstAt>(&key) {
            Ok(Err(ConstError::Open)) if !running.is_empty() => Err(ConstError::Pending),
            Ok(v) => v,
            Err(e) => Err(ConstError::Failed(Box::new(Msg::at(
                at,
                Msg::internal(e.to_string()),
            )))),
        }
    }
}

/// A constant's run: the program of items `main` then the expressions at `values`, each bound
/// by a top-level `let`, checked within `within`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RunKey {
    pub(crate) scope: Scope,
    pub(crate) build: Build,
    pub(crate) tops: bool,
    pub(crate) within: Within,
    pub(crate) main: Vec<ItemId>,
    pub(crate) values: Vec<SourceId>,
}

impl RunKey {
    fn new(
        scope: &Scope,
        build: &Build,
        tops: bool,
        within: Within,
        main: &[ItemId],
        values: &[SourceId],
    ) -> Self {
        RunKey {
            scope: scope.clone(),
            build: build.clone(),
            tops,
            within,
            main: main.to_vec(),
            values: values.to_vec(),
        }
    }
    pub(crate) fn values<'a>(&self, db: &'a Db) -> Values<'a> {
        Values {
            db,
            scope: self.scope.clone(),
            build: self.build.clone(),
            tops: self.tops,
            within: self.within.clone(),
        }
    }
}

/// The top level of a constant evaluation run, checked as one body.
pub(crate) fn run_top(db: &Db, k: &RunKey) -> Result<check::BodyAnswer, DbError> {
    let d = linked::declared(db, &k.scope)?;
    let bodies = crate::check_cx::DbBodies::new(db, &k.scope);
    let keyed = DbKeyed::scoped(db, k.scope.clone(), &k.build, k.tops);
    let consts = k.values(db);
    let mut c = crate::checker(
        crate::CheckCx {
            d: &d,
            bodies: &bodies,
            consts: &consts,
            keyed: &keyed,
        },
        k.build.clone(),
        Some(crate::Seed { top: &k.main }),
    );
    for at in &k.values {
        c.value(at.clone());
    }
    Ok(c.finish())
}

/// `marked_run_top(run)`: a run's top level lowered and marked lent where it lends
/// ([`cpl_own::mark_top`]).
pub(crate) fn marked_run_top(db: &Db, k: &RunKey) -> Result<lower::Lowered, DbError> {
    let d = crate::db_items::DbItems::new(db, &k.scope);
    let t = db.get::<linked::RunTop>(k)?.0;
    let keyed = DbKeyed::scoped(db, k.scope.clone(), &k.build, k.tops);
    let mut low = lower::lower(&d, &t, Default::default(), &k.values(db));
    let view = crate::inputs::OwnView(&d);
    crate::own::mark_top(&view, &mut low.funcs, &mut low.globals, &keyed.lends());
    Ok(low)
}

/// The program's top-level items, each with its syntax: what a constant's run is made of.
fn statements(ids: &[ItemId], items: &dyn Bodies) -> Vec<(ItemId, next::Item)> {
    (ids.iter())
        .filter_map(|id| Some((id.clone(), items.item(id)?)))
        .collect()
}

/// `const_at(scope, build, tops, at)`: the value of the constant expression at `at`: the
/// batch's, or worked out by a run of its own. One that reads itself has none.
pub(crate) fn const_at(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
    running: &[Key],
    at: &SourceId,
) -> Result<Value, DbError> {
    let key = (at.item.clone(), at.span);
    let batch = db.get::<linked::ConstBatch>(&(scope.clone(), build.clone(), tops))?;
    if let Some(v) = batch.get(&key) {
        return Ok(v.clone());
    }
    let reads = db.get::<linked::ConstReads>(&(scope.clone(), key.clone()))?;
    if reads.contains(&key) {
        // The cycle is said once, at its first constant; the others have no value yet.
        let mut cycle = vec![key.clone()];
        for k in reads.iter() {
            if db
                .get::<linked::ConstReads>(&(scope.clone(), k.clone()))?
                .contains(&key)
            {
                cycle.push(k.clone());
            }
        }
        if cycle.iter().min_by_key(|k| (k.1, &k.0)) != Some(&key) {
            return Ok(Err(ConstError::Pending));
        }
        // For a direct self-reference the body checker reports the cycle
        // at the name itself. Leave the initializer pending, as for the
        // other members of a cycle, so it is still checked in full.
        let bodies = crate::check_cx::DbBodies::new(db, scope);
        if let Some(next::Decl::Const(c)) = bodies.item(&at.item).and_then(|i| i.decl()) {
            if let (Some(name), Some(init)) = (c.name(), c.value()) {
                if names(&init).contains(name.text()) {
                    return Ok(Err(ConstError::Pending));
                }
            }
        }
        let msg = Msg::verdict(
            codes::DEFINITION_CYCLE,
            "this constant reads itself while it is worked out, so it has no value",
        );
        return Ok(Err(ConstError::Failed(Box::new(Msg::at(at.clone(), msg)))));
    }
    let d = linked::declared(db, scope)?;
    let bodies = crate::check_cx::DbBodies::new(db, scope);
    let r = Run::new(db, &d, &bodies, scope, build, tops, running);
    Ok(match expr_at(&bodies, at) {
        // A literal is its value: no program is checked to read it (std's `NTT_P1`, which
        // its own signatures' `Mod<NTT_P1>` ask for while std is checked).
        Some(next::Expr::Literal(l)) if l.token().is_some_and(|t| t.kind() == TokenKind::Int) => {
            let t = l.token().map(|t| t.text().to_string()).unwrap_or_default();
            Ok(cpl_syntax::literal::int_value(&t)
                .and_then(|v| i64::try_from(v).ok())
                .map(Scalar::Int))
        }
        Some(e) => r.run(&at.item, &e)?,
        None => Err(ConstError::Failed(Box::new(Msg::at(
            at.clone(),
            Msg::internal("a constant's expression is not in its item"),
        )))),
    })
}

/// `const_batch(scope, build, tops)`: the batch's values ([`Run::batch`]).
pub(crate) fn const_batch(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
) -> Result<BTreeMap<Key, Value>, DbError> {
    let d = linked::declared(db, scope)?;
    let bodies = crate::check_cx::DbBodies::new(db, scope);
    Run::new(db, &d, &bodies, scope, build, tops, &[]).batch()
}

/// `const_reads(scope, key)`: the program's constants the one at `key` reads, at any depth,
/// by name; it reads itself when it is among them.
pub(crate) fn const_reads(db: &Db, scope: &Scope, key: &Key) -> Result<BTreeSet<Key>, DbError> {
    let d = linked::declared(db, scope)?;
    let bodies = crate::check_cx::DbBodies::new(db, scope);
    let Some(e) = expr_at(&bodies, &key.0.at(key.1)) else {
        return Ok(BTreeSet::new());
    };
    let named = names(&e);
    let indirect = reads_through(&d, &bodies, &named);
    let mut out = BTreeSet::new();
    for (k, s) in &statements(&d.statements, &bodies) {
        let Some(next::Decl::Const(c)) = s.decl() else {
            continue;
        };
        if let (Some(name), Some(init)) = (c.name(), c.value()) {
            if named.contains(name.text()) || indirect.contains(name.text()) {
                let read = (k.clone(), init.syntax().span());
                out.extend(
                    db.get::<linked::ConstReads>(&(scope.clone(), read.clone()))?
                        .iter()
                        .cloned(),
                );
                out.insert(read);
            }
        }
    }
    Ok(out)
}

/// The constants read by the program functions and structs that `named` reaches, name by
/// name: a constant a type there names is read when those items are checked, before any run
/// (`fn f() -> Int: S(Mod(3)).m.v` with `struct S: m: Mod<P>` reads `P`).
fn reads_through(d: &Decls, items: &dyn Bodies, named: &BTreeSet<String>) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<String> = named.iter().cloned().collect();
    let mut reads = BTreeSet::new();
    while let Some(name) = todo.pop() {
        use cpl_items::decls::Named;
        let (item, locals): (_, BTreeSet<&str>) = match d.named(d.program, &name) {
            // Imported bodies resolve their names in their own module. A
            // generic there (such as Mod's P) cannot read a program constant.
            Some(Named::Fn(f)) if d.fns[f].module == d.program => {
                let f = &d.fns[f];
                let generics = f.generics.iter().map(|g| d.text(*g));
                let params = f.params.iter().map(|p| p.name.as_str());
                (&f.item, generics.chain(params).collect())
            }
            Some(Named::Struct(s)) if d.structs[s].module == d.program => {
                let s = &d.structs[s];
                (&s.item, s.generics.iter().map(String::as_str).collect())
            }
            Some(
                Named::Fn(_)
                | Named::Struct(_)
                | Named::Trait(_)
                | Named::Alias(_)
                | Named::Refused(_)
                | Named::Const(_)
                | Named::Context(_)
                | Named::Module(_),
            )
            | None => continue,
        };
        let Some(syntax) = items.item(item).filter(|_| seen.insert(item.clone())) else {
            continue;
        };
        for n in syntax.syntax().descendants() {
            if let Some(t) = next::PathType::cast(n.clone()) {
                reads.extend(
                    t.segments()
                        .filter(|s| !locals.contains(s.text()))
                        .map(|s| s.text().to_string()),
                );
            }
            if let Some(token) = next::NameRef::cast(n).and_then(|r| r.ident()) {
                let name = token.text();
                if locals.contains(name) {
                    continue;
                }
                if matches!(d.named(d.program, name), Some(Named::Const(c)) if d.consts[c].module == d.program)
                {
                    reads.insert(name.to_string());
                } else {
                    todo.push(name.to_string());
                }
            }
        }
    }
    reads
}

/// The expression at `at`, in any module's item.
fn expr_at(items: &dyn Bodies, at: &SourceId) -> Option<next::Expr> {
    (items.item(&at.item)?.syntax().descendants())
        .filter_map(next::Expr::cast)
        .find(|e| e.syntax().span() == at.span)
}

/// What a constant's run reads: the scope's declarations and items, and the answers of `scope`
/// under `build`, inside the runs working out `running`.
struct Run<'a> {
    db: &'a Db,
    d: &'a Decls,
    scope: &'a Scope,
    build: &'a Build,
    tops: bool,
    running: &'a [Key],
    main: Vec<(ItemId, next::Item)>,
    items: &'a dyn Bodies,
}

impl<'a> Run<'a> {
    fn new(
        db: &'a Db,
        d: &'a Decls,
        loaded: &'a dyn Bodies,
        scope: &'a Scope,
        build: &'a Build,
        tops: bool,
        running: &'a [Key],
    ) -> Self {
        let main = statements(&d.statements, loaded);
        Run {
            db,
            d,
            scope,
            build,
            tops,
            running,
            main,
            items: loaded,
        }
    }

    /// The values of the program's constants and top-level domain ends that read only each
    /// other, worked out by one run: each is a `let` of a program of its own. Empty when that
    /// run does not finish, or when there is only one: a batch of one is the run `const_at`
    /// does for it alone, so it runs once, not twice when it runs out of steps.
    fn batch(&self) -> Result<BTreeMap<Key, Value>, DbError> {
        let mut bound = BTreeSet::new();
        let mut consts = BTreeSet::new();
        for (_, s) in &self.main {
            match (s.stmt(), s.decl()) {
                (Some(next::Stmt::Let(l)), _) => {
                    let mut pats = l.patterns();
                    if let (Some(p), None) = (pats.next(), pats.next()) {
                        bound.extend(check::plain_name(&p));
                    }
                }
                (_, Some(next::Decl::Domain(dom))) => {
                    bound.extend(dom.name().map(|n| n.text().to_string()));
                }
                (_, Some(next::Decl::Const(c))) => {
                    consts.extend(c.name().map(|n| n.text().to_string()));
                }
                _ => {}
            }
        }
        let mut admitted: BTreeSet<String> = BTreeSet::new();
        let mut keys = Vec::new();
        for (k, s) in &self.main {
            // A run that checks an item whose type names a constant reads that constant's
            // answer, so it runs alone, after the batch.
            let closed = |e: &next::Expr, admitted: &BTreeSet<String>| {
                let named = names(e);
                (named.iter())
                    .all(|n| admitted.contains(n) || !(bound.contains(n) || consts.contains(n)))
                    && reads_through(self.d, self.items, &named).is_disjoint(&consts)
            };
            match s.decl() {
                Some(next::Decl::Const(c)) => {
                    let (Some(name), Some(init)) = (c.name(), c.value()) else {
                        continue;
                    };
                    if closed(&init, &admitted) {
                        keys.push((k.clone(), init.syntax().span()));
                        admitted.insert(name.text().to_string());
                    }
                }
                Some(next::Decl::Domain(dom)) => {
                    let ends: Vec<next::Expr> = match dom.size() {
                        Some(next::Expr::Range(r)) if r.step().is_none() => {
                            match (r.lo(), r.hi()) {
                                (Some(lo), Some(hi)) => vec![lo, hi],
                                _ => vec![],
                            }
                        }
                        Some(next::Expr::List(l)) => {
                            let xs: Vec<next::Expr> = l.elems().collect();
                            if xs.len() == 1 {
                                xs
                            } else {
                                vec![]
                            }
                        }
                        _ => vec![],
                    };
                    for e in ends.into_iter().filter(|e| closed(e, &admitted)) {
                        keys.push((k.clone(), e.syntax().span()));
                    }
                }
                _ => {}
            }
        }
        if keys.len() < 2 {
            return Ok(BTreeMap::new());
        }
        let values: Vec<SourceId> = keys.iter().map(|(k, span)| k.at(*span)).collect();
        let within = Within {
            running: vec![],
            batch: true,
        };
        Ok(
            match self.execute(RunKey::new(
                self.scope,
                self.build,
                self.tops,
                within,
                &[],
                &values,
            ))? {
                Some(Ok(vs)) => keys.into_iter().zip(vs.into_iter().map(Ok)).collect(),
                None | Some(Err(_)) => BTreeMap::new(),
            },
        )
    }

    /// `e` checked, lowered and linked as the value of a program of its own, after the
    /// program's constants it names that have values, then run on the engine.
    fn run(&self, item: &ItemId, e: &next::Expr) -> Result<Value, DbError> {
        let named = names(e);
        let span = e.syntax().span();
        let outer = Within {
            running: self.running.to_vec(),
            batch: false,
        };
        let within = outer.and((item.clone(), span));
        let values = RunKey::new(self.scope, self.build, self.tops, within.clone(), &[], &[])
            .values(self.db);
        let mut items = Vec::new();
        for (k, s) in &self.main {
            let Some(next::Decl::Const(c)) = s.decl() else {
                continue;
            };
            if let (Some(name), Some(init)) = (c.name(), c.value()) {
                if named.contains(name.text())
                    && matches!(
                        check::Consts::value(&values, k.at(init.syntax().span())),
                        Ok(Some(_))
                    )
                {
                    items.push(k.clone());
                }
            }
        }
        let value = [item.at(span)];
        let failed = |code, text: String| {
            Err(ConstError::Failed(Box::new(Msg::at(
                item.at(span),
                Msg::verdict(code, text),
            ))))
        };
        Ok(match self.execute(RunKey::new(self.scope, self.build, self.tops, within, &items, &value))? {
            Some(Ok(mut vs)) => Ok(vs.pop().flatten()),
            // What the engine cannot run yet runs at start-up instead.
            None | Some(Err(Stop::Input)) => Err(ConstError::Open),
            Some(Err(Stop::Trap(t))) if matches!(t.fault, Fault::Internal(_)) => {
                Err(ConstError::Open)
            }
            Some(Err(Stop::Trap(t))) => {
                let what = if t.msg.is_empty() {
                    t.fault.message().to_string()
                } else {
                    t.msg
                };
                failed(
                    Code(t.fault.code()),
                    format!("working out this constant traps: {what}"),
                )
            }
            Some(Err(Stop::Budget)) => failed(
                codes::CONST_BUDGET,
                format!(
                    "working out this constant took more than {BUDGET} steps; compute it at run time with `let`"
                ),
            ),
        })
    }

    /// Runs `run` on the engine: the values of the globals its `let`s bind, or none when it is
    /// not a program this run can build.
    fn execute(&self, run: RunKey) -> Result<Option<Globals>, DbError> {
        let t = self.db.get::<linked::RunTop>(&run)?.0;
        // The program's own domains are declared by statements this run leaves out; one the
        // expression reads fails to lower.
        if (t.msgs.iter()).any(|m| m.refusal != Some(Unbuilt::UndeclaredTopDomain)) {
            return Ok(None);
        }
        let gs: Vec<usize> = (t.stmts().iter())
            .filter_map(|s| match s {
                check::TStmt::Let(check::VarRef::Global(g), _) => Some(*g),
                _ => None,
            })
            .collect();
        let Some(gs) = gs.get(gs.len().wrapping_sub(run.values.len())..) else {
            return Ok(None);
        };
        let low = self.db.get::<linked::MarkedRunTop>(&run)?.0;
        if !low.errors.is_empty() {
            return Ok(None);
        }
        let d = self.d;
        let keyed = DbKeyed::scoped(self.db, self.scope.clone(), self.build, self.tops);
        let consts = run.values(self.db);
        // A field naming the constant being worked out is still open here; link says so if
        // what the constant reads lays that struct out.
        let reached = crate::Reached::run(&keyed, self.build, d, &run)?;
        // Only what the constants read is linked: a fn whose signature names a constant still
        // being worked out (`fn f(x: Mod<P>) -> Mod<P>` while `P` is) has no instance yet.
        let (mut prog, reach) = reached.build(
            cpl_items::views::Marks::role_fns(d, cpl_items::decls::Role::Trace),
            &consts,
            &[],
            cpl_base::build::RootSet::Main,
            false,
        );
        if reach.iter().any(|r| reached.said(r) != Default::default()) {
            return Ok(None);
        }
        crate::staged::own_lowered(self.db, &reached.ctx, &mut prog, false);
        let Ok(canon) = linked::canon::assemble(self.db, &reached.ctx, &mut prog) else {
            return Ok(None);
        };
        Ok(Some(cpl_engine::eval(&prog, &canon, gs, BUDGET).map(
            |words| {
                (gs.iter().zip(words))
                    .map(|(&g, w)| scalar(prog.globals.get(g), &w))
                    .collect()
            },
        )))
    }
}

/// The value the words `w` of a global of type `ty` hold, if it is a scalar.
fn scalar(ty: Option<&CTy>, w: &[u64]) -> Option<Scalar> {
    let w = w.first().copied().unwrap_or(0);
    match ty? {
        CTy::Int => Some(Scalar::Int(w as i64)),
        CTy::U64 => Some(Scalar::U64(w)),
        CTy::F64 => Some(Scalar::F64(w)),
        CTy::Bool => Some(Scalar::Bool(w != 0)),
        CTy::Char => Some(Scalar::Char(w as u8)),
        _ => None,
    }
}

/// The names `e` reads.
fn names(e: &next::Expr) -> BTreeSet<String> {
    (e.syntax().descendants())
        .filter_map(next::NameRef::cast)
        .filter_map(|n| n.ident())
        .map(|t| t.text().to_string())
        .collect()
}
