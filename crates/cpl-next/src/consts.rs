//! The `const_value` query (`handbook/design/next/incremental.md`): a constant expression's
//! value, worked out by running it on the engine, the one evaluator. The checker asks through
//! `check::Consts`, so it holds no evaluator of its own.
use crate::linked::{self, DbKeyed, Scope};
use crate::{check, diag::Msg, inst, lower, own};
use check::ConstError;
use cpl_diag::{codes, Code};
use cpl_next_db::db::{Db, DbError};
use cpl_next_decls::views::Bodies;
use cpl_next_decls::{decls::Decls, modules, modules::Loaded};
use cpl_next_engine::Stop;
use cpl_next_ir::build::Build;
use cpl_next_ir::ids::{ItemId, SourceId};
use cpl_next_ir::ops::{Fault, Scalar};
use cpl_next_ir::prog::CTy;
use cpl_next_ir::unbuilt::Unbuilt;
use cpl_next_syntax::ast::{self as next, AstNode};
use cpl_next_syntax::TokenKind;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The steps a constant may take (each fn entered and each jump taken back is one), the same
/// on every machine (R01.6.8).
pub(crate) const BUDGET: u64 = 10_000_000;

/// A constant expression: the item it is written in and where.
pub(crate) type Key = (ItemId, cpl_diag::Span);
pub(crate) type Value = Result<Option<Scalar>, ConstError>;

/// How a check reads the constant values it asks for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ask {
    /// As they are: a check of the program or of a body.
    Alone,
    /// From inside the run working out another constant: one decided at run time is that
    /// outer check's to say.
    Run,
    /// From inside the run working out the batch: none has a value yet.
    Batch,
}

/// The constant values the checks of one scope read under one build, each its `const_at`
/// answer.
pub(crate) struct Values<'a> {
    pub(crate) db: &'a Db,
    pub(crate) scope: Scope,
    pub(crate) build: Build,
    pub(crate) tops: bool,
    pub(crate) ask: Ask,
}

impl check::Consts for Values<'_> {
    fn value(&self, at: SourceId) -> Value {
        if self.ask == Ask::Batch {
            return Err(ConstError::Pending);
        }
        let key = (
            self.scope.clone(),
            self.build.clone(),
            self.tops,
            at.clone(),
        );
        match self.db.get::<linked::ConstAt>(&key) {
            Ok(Err(ConstError::Open)) if self.ask == Ask::Run => Err(ConstError::Pending),
            Ok(v) => v,
            Err(e) => Err(ConstError::Failed(Box::new(Msg::at(
                at,
                Msg::internal(e.to_string()),
            )))),
        }
    }
}

/// The program's top-level items, each with its syntax: what a constant's run is made of.
fn statements(ids: &[ItemId], items: &dyn Bodies) -> Vec<(ItemId, next::Item)> {
    (ids.iter())
        .filter_map(|id| Some((id.clone(), items.item(id)?)))
        .collect()
}

fn load(db: &Db, scope: &Scope) -> Loaded {
    match scope {
        Scope::Program(root) => modules::load(db, root),
        Scope::Std => modules::load_std(db),
    }
}

/// `const_at(scope, build, tops, at)`: the value of the constant expression at `at`: the
/// batch's, or worked out by a run of its own. One that reads itself has none.
pub(crate) fn const_at(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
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
        let msg = Msg::verdict(
            codes::DEFINITION_CYCLE,
            "this constant reads itself while it is worked out, so it has no value",
        );
        return Ok(Err(ConstError::Failed(Box::new(Msg::at(at.clone(), msg)))));
    }
    let d = linked::declared(db, scope)?;
    let loaded = load(db, scope);
    let r = Run::new(db, &d, &loaded, scope, build, tops);
    Ok(match expr_at(&loaded, at) {
        // A literal is its value: no program is checked to read it (std's `NTT_P1`, which
        // its own signatures' `Mod<NTT_P1>` ask for while std is checked).
        Some(next::Expr::Literal(l)) if l.token().is_some_and(|t| t.kind() == TokenKind::Int) => {
            let t = l.token().map(|t| t.text().to_string()).unwrap_or_default();
            Ok(cpl_next_syntax::literal::int_value(&t)
                .and_then(|v| i64::try_from(v).ok())
                .map(Scalar::Int))
        }
        Some(e) => r.run(&at.item, &e),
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
    let loaded = load(db, scope);
    Ok(Run::new(db, &d, &loaded, scope, build, tops).batch())
}

/// `const_reads(scope, key)`: the program's constants the one at `key` reads, at any depth,
/// by name; it reads itself when it is among them.
pub(crate) fn const_reads(db: &Db, scope: &Scope, key: &Key) -> Result<BTreeSet<Key>, DbError> {
    let d = linked::declared(db, scope)?;
    let loaded = load(db, scope);
    let Some(e) = expr_at(&loaded, &key.0.at(key.1)) else {
        return Ok(BTreeSet::new());
    };
    let named = names(&e);
    let mut out = BTreeSet::new();
    for (k, s) in &statements(&d.statements, &loaded) {
        let Some(next::Decl::Const(c)) = s.decl() else {
            continue;
        };
        if let (Some(name), Some(init)) = (c.name(), c.value()) {
            if named.contains(name.text()) {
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

/// The expression at `at`, in any module's item.
fn expr_at(items: &dyn Bodies, at: &SourceId) -> Option<next::Expr> {
    (items.item(&at.item)?.syntax().descendants())
        .filter_map(next::Expr::cast)
        .find(|e| e.syntax().span() == at.span)
}

/// What a constant's run reads: the scope's declarations and items, and the answers of `scope`
/// under `build`.
struct Run<'a> {
    db: &'a Db,
    d: &'a Decls,
    loaded: &'a Loaded,
    scope: &'a Scope,
    build: &'a Build,
    tops: bool,
    main: Vec<(ItemId, next::Item)>,
}

impl<'a> Run<'a> {
    fn new(
        db: &'a Db,
        d: &'a Decls,
        loaded: &'a Loaded,
        scope: &'a Scope,
        build: &'a Build,
        tops: bool,
    ) -> Self {
        let main = statements(&d.statements, loaded);
        Run {
            db,
            d,
            loaded,
            scope,
            build,
            tops,
            main,
        }
    }
    /// The answers a run reads, as `ask` reads them.
    fn values(&self, ask: Ask) -> Values<'a> {
        Values {
            db: self.db,
            scope: self.scope.clone(),
            build: self.build.clone(),
            tops: self.tops,
            ask,
        }
    }

    /// The values of the program's constants and top-level domain ends that read only each
    /// other, worked out by one run: each is a `let` of a program of its own. Empty when that
    /// run does not finish; each is then worked out alone.
    fn batch(&self) -> BTreeMap<Key, Value> {
        let mut bound = HashSet::new();
        let mut consts = HashSet::new();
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
        let mut admitted: HashSet<String> = HashSet::new();
        let mut keys = Vec::new();
        for (k, s) in &self.main {
            let closed = |e: &next::Expr, admitted: &HashSet<String>| {
                (names(e).iter())
                    .all(|n| admitted.contains(n) || !(bound.contains(n) || consts.contains(n)))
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
        if keys.is_empty() {
            return BTreeMap::new();
        }
        let values: Vec<SourceId> = keys.iter().map(|(k, span)| k.at(*span)).collect();
        match self.execute(&[], &values, Ask::Batch) {
            Ran::Values(vs) => keys.into_iter().zip(vs.into_iter().map(Ok)).collect(),
            Ran::Open | Ran::Stop(_) => BTreeMap::new(),
        }
    }

    /// `e` checked, lowered and linked as the value of a program of its own, after the
    /// program's constants it names that have values, then run on the engine.
    fn run(&self, item: &ItemId, e: &next::Expr) -> Value {
        let named = names(e);
        let mut items = Vec::new();
        for (k, s) in &self.main {
            let Some(next::Decl::Const(c)) = s.decl() else {
                continue;
            };
            if let (Some(name), Some(init)) = (c.name(), c.value()) {
                if named.contains(name.text())
                    && matches!(
                        check::Consts::value(&self.values(Ask::Run), k.at(init.syntax().span())),
                        Ok(Some(_))
                    )
                {
                    items.push(k.clone());
                }
            }
        }
        let span = e.syntax().span();
        let value = [item.at(span)];
        let failed = |code, text: String| {
            Err(ConstError::Failed(Box::new(Msg::at(
                item.at(span),
                Msg::verdict(code, text),
            ))))
        };
        match self.execute(&items, &value, Ask::Run) {
            Ran::Values(mut vs) => Ok(vs.pop().flatten()),
            // What the engine cannot run yet runs at start-up instead.
            Ran::Open | Ran::Stop(Stop::Input) => Err(ConstError::Open),
            Ran::Stop(Stop::Trap(t)) if matches!(t.fault, Fault::Internal(_)) => {
                Err(ConstError::Open)
            }
            Ran::Stop(Stop::Trap(t)) => {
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
            Ran::Stop(Stop::Budget) => failed(
                codes::CONST_BUDGET,
                format!(
                    "working out this constant took more than {BUDGET} steps; compute it at run time with `let`"
                ),
            ),
        }
    }

    /// Runs the program of items `main` then the expressions at `values`, each bound by a
    /// top-level `let`, on the engine: the values of the globals those `let`s bind.
    fn execute(&self, main: &[ItemId], values: &[SourceId], ask: Ask) -> Ran {
        let lets = values.len();
        let keyed = DbKeyed::scoped(self.db, self.scope.clone(), self.build, self.tops);
        let consts = self.values(ask);
        let mut c = crate::checker(
            self.d,
            self.loaded,
            check::Answers {
                consts: &consts,
                keyed: &keyed,
            },
            self.build.clone(),
            &check::Ids::default(),
            Some(crate::Seed { top: main }),
        );
        for at in values {
            c.value(at.clone());
        }
        let mut t = c.finish();
        // The `@reject` requirements of the generic calls the run makes, as the program's build
        // decides them.
        t.msgs.extend(check::top_decided(&keyed, &t.typed.calls));
        // The program's own domains are declared by statements this run leaves out; one the
        // expression reads fails to lower.
        if (t.msgs.iter()).any(|m| m.refusal != Some(Unbuilt::UndeclaredTopDomain)) {
            return Ran::Open;
        }
        let gs: Vec<usize> = (t.stmts().iter())
            .filter_map(|s| match s {
                check::TStmt::Let(check::VarRef::Global(g), _) => Some(*g),
                _ => None,
            })
            .collect();
        let Some(gs) = gs.get(gs.len().wrapping_sub(lets)..) else {
            return Ran::Open;
        };
        let mut low = lower::lower(self.d, &t, self.build.checks, &consts, self.loaded);
        if !low.errors.is_empty() {
            return Ran::Open;
        }
        let d = self.d;
        // A field naming the constant being worked out is still open here; link says so if
        // what the constant reads lays that struct out.
        // A constant's run reads the same keyed answers as the program's, under the build
        // constants are worked out in.
        let build = self.build.clone();
        crate::mark_top(d, &mut low, &keyed.lends());
        let reached = crate::Reached::new(&keyed, &build, d, &t, &low);
        // Only what the constants read is linked: a fn whose signature names a constant still
        // being worked out (`fn f(x: Mod<P>) -> Mod<P>` while `P` is) has no instance yet.
        let (mut prog, reach) = reached.link(
            cpl_next_decls::views::Marks::role_fns(d, cpl_next_decls::decls::Role::Trace),
            &consts,
            &[],
            false,
        );
        if reach.iter().any(|r| reached.said(r) != Default::default()) {
            return Ran::Open;
        }
        let reached_fns: Vec<_> = crate::linked_bodies(&reached, &reach)
            .map(|(_, f)| f)
            .collect();
        let owned = own::after(d, &mut prog, low.funcs.iter().chain(&reached_fns));
        if !owned.errors.is_empty() {
            return Ran::Open;
        }
        let Ok(canon) = inst::canonicalize(&mut prog, &cpl_next_own::expand_calls) else {
            return Ran::Open;
        };
        if !prog.errors.is_empty() {
            return Ran::Open;
        }
        match cpl_next_engine::eval(&prog, &canon, gs, BUDGET) {
            Ok(words) => Ran::Values(
                (gs.iter().zip(words))
                    .map(|(&g, w)| scalar(prog.globals.get(g), &w))
                    .collect(),
            ),
            Err(stop) => Ran::Stop(stop),
        }
    }
}

/// What running a program of constants made of them.
enum Ran {
    /// It is not a program this run can build.
    Open,
    Stop(Stop),
    Values(Vec<Option<Scalar>>),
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
fn names(e: &next::Expr) -> HashSet<String> {
    (e.syntax().descendants())
        .filter_map(next::NameRef::cast)
        .filter_map(|n| n.ident())
        .map(|t| t.text().to_string())
        .collect()
}
