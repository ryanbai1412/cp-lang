//! Keeping a lent value (R05.7). Every value carries the sources it borrows from: a read
//! parameter (lent by the caller), a local it views, a temporary, or top-level state. A value
//! may be stored only where every source outlives the storage, returned only from parameters
//! the signature's `lends` names, and never given to a parameter that takes ownership.
use super::{root, var_name, Var};
use crate::generic::Bodies;
use cpl_base::msg::Msg;
use cpl_diag::codes;
use cpl_ir::ir::{Arg, Expr, Func, FuncKey, Mode, Passed, Place, Stmt, Target, EK};
use cpl_ty::ty::{ByValue, FnId, Ty};
use std::collections::{BTreeMap, BTreeSet};

mod cache;
mod caps;
mod fn_lends;
pub(crate) use fn_lends::globals_named;
mod holds;
mod live;
mod region;
use live::Loan;

/// The table a `@memo` fn keeps: named like a hoisted temporary, but it lives as long as the fn.
const MEMO: &str = "$memo";

/// What a value borrows from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Src {
    /// A parameter the caller lends: it outlives the call.
    Caller(usize),
    /// A local of this body, which dies when its block ends.
    Local(usize),
    /// A top-level variable the file body declares.
    Global(usize),
    /// An unnamed temporary, which dies at the end of its statement.
    Temp,
    /// State that outlives every body that reads it: top-level state seen from a fn.
    Static,
    /// What a held fn captures (R05.10.2, R05.10.14): it lives as long as the variable, which
    /// stays free to change between uses. A parameter's outlives the call, so a fn copied out
    /// of it may be returned without `lends`.
    Caps(Var),
}

type Srcs = BTreeSet<Src>;

/// An arm and the inequality established on entry, if any.
type Arm<'s> = (&'s [Stmt<Ty>], Option<(Var, Var)>);

/// When storage dies: with its block. Order within a block doesn't matter (decision 760): there
/// are no destructors, and a lend freezes its sources while the storage holding it lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Life {
    depth: usize,
}

pub(super) struct Keep<'a> {
    b: &'a Bodies<'a>,
    f: &'a Func<Ty>,
    /// Whether this is the file body or its multitest case, whose top-level variables are its own.
    main: bool,
    depth: usize,
    life: BTreeMap<Var, Life>,
    /// What each variable's value borrows from; absent when it borrows nothing.
    loans: BTreeMap<Var, Loan>,
    /// The parameter positions the signature's `lends` names.
    lends_out: BTreeSet<usize>,
    /// Whether this is a lambda, whose result may borrow what it uses (R05.10.18).
    lambda: bool,
    /// Whether this lambda returns a value borrowing its captures, params or top-level state.
    pub(super) returns_lent: bool,
    near: u32,
    /// Writes to sources of lent values, by the value, not yet followed by its use.
    pending: BTreeMap<Var, Vec<live::Wrote>>,
    /// What the walks around this point lend for their body; each a lender's cell or a loop.
    walks: Vec<live::Walk>,
    pub(super) conflicts: super::conflicts::Conflicts<'a>,
    via_fn: bool,
    /// Where the body last read each place into a value: the label of a write it conflicts with.
    read_at: BTreeMap<crate::check::place::Pl, u32>,
    /// The bindings holding a lent value, which own nothing to write through (R05.3.8).
    relent: BTreeSet<Var>,
    /// Each active cell and the mutable arguments that can own its contents.
    /// Unlike the value's borrow sources these persist across assignments.
    cells: BTreeMap<Var, Vec<Var>>,
    /// The lender cells each value re-lends: a write through one is a write to what it lends.
    via: BTreeMap<Var, BTreeSet<Var>>,
    /// The sites whose write to a variable is a move out of it.
    moves: BTreeSet<u32>,
    /// How often each variable is named or bound in the body.
    seen: BTreeMap<Var, usize>,
    loops: Vec<super::Exits<live::Flow>>,
    /// Whether this path has returned, continued or broken out.
    gone: bool,
    pub(super) errors: Vec<Msg>,
}

impl<'a> Keep<'a> {
    pub(super) fn new(b: &'a Bodies<'a>, i: usize) -> Self {
        let f = b.funcs[i];
        let lends_out = match f.key {
            FuncKey::Decl(g) | FuncKey::Ctx(g, _) | FuncKey::Lent(g, _)
                if b.d.declares_lends(g) =>
            {
                b.d.lends(g)
            }
            FuncKey::Decl(_)
            | FuncKey::Ctx(..)
            | FuncKey::Lent(..)
            | FuncKey::Main
            | FuncKey::Case
            | FuncKey::Lambda(_)
            | FuncKey::Const(_) => BTreeSet::new(),
        };
        let mut k = Keep {
            b,
            f,
            main: matches!(f.key, FuncKey::Main | FuncKey::Case),
            depth: 0,
            life: BTreeMap::new(),
            loans: BTreeMap::new(),
            lends_out,
            lambda: matches!(f.key, FuncKey::Lambda(_)),
            returns_lent: false,
            near: 0,
            pending: BTreeMap::new(),
            walks: Vec::new(),
            conflicts: super::conflicts::Conflicts::new(b, i),
            via_fn: false,
            read_at: BTreeMap::new(),
            relent: BTreeSet::new(),
            cells: BTreeMap::new(),
            via: BTreeMap::new(),
            moves: BTreeSet::new(),
            seen: live::occurrences(b, &[&f.body]),
            loops: Vec::new(),
            gone: false,
            errors: Vec::new(),
        };
        for (n, &(l, m)) in f.params.iter().enumerate() {
            k.life.insert(Var::Local(l), Life { depth: 0 });
            if n < f.n_captures || m == Mode::Read {
                k.loans.insert(Var::Local(l), Loan::caller(l));
            }
        }
        k
    }
    pub(super) fn run(&mut self) {
        let f = self.f;
        // The params (a lambda's captures among them) are the caller's: they outlive the body.
        self.inner(&f.body);
    }
    fn inner(&mut self, b: &[Stmt<Ty>]) {
        self.depth += 1;
        for s in b {
            if self.gone {
                break;
            }
            self.stmt(s);
        }
        self.depth -= 1;
    }
    fn born(&mut self, v: Var, depth: usize) -> Life {
        *self.life.entry(v).or_insert(Life { depth })
    }
    fn stmt(&mut self, s: &Stmt<Ty>) {
        let uses = self.live(s);
        match s {
            // A walk reads as a loop over its fields (check.md 5.3a).
            Stmt::Walk { body, .. } => self.turns(&self.scoped(&[body]), body, &[]),
            Stmt::Let(l, e) => {
                self.expr(e);
                self.conflicts.hoist(*l, e);
                self.conflicts.bound(Var::Local(*l), e);
                self.born(Var::Local(*l), self.depth);
                self.store(Some(Var::Local(*l)), self.loan(e, &uses), e.site, true);
            }
            Stmt::Assign(p, e) => {
                self.expr(e);
                let dest = root(self.b, p);
                if let (true, Some(Var::Global(g))) = (self.main, dest) {
                    self.born(Var::Global(g), self.depth);
                }
                let whole = matches!(p, Place::Local(_) | Place::Global(_));
                if let Some(v) = dest {
                    self.conflicts.assigned(v, e, whole);
                }
                self.store(dest, self.loan(e, &uses), e.site, whole);
            }
            Stmt::Return(Some(e)) => {
                let srcs = self.returned(e);
                self.ret(srcs, e.site);
                self.gone = true;
            }
            Stmt::Yield(e) | Stmt::Expr(e) | Stmt::Fact(e) => self.expr(e),
            Stmt::If(c, a, b) => {
                self.expr(c);
                let proof = super::unequal::unequal(c);
                self.paths([(a.as_slice(), proof.holds), (b.as_slice(), proof.fails)].into_iter());
            }
            Stmt::Switch(c, arms) => {
                self.expr(c);
                self.paths(arms.iter().map(|arm| (arm.as_slice(), None)));
            }
            Stmt::Loop(body, step, _) => {
                let scoped = self.scoped(&[body, step]);
                self.turns(&scoped, body, step);
            }
            Stmt::Region {
                target,
                args,
                body,
                var,
                lend,
                bound,
                site,
                ..
            } => self.region(target, args, body, *var, (*lend, *bound), *site),
            Stmt::Return(None) => self.gone = true,
            Stmt::Break | Stmt::Continue => {
                let flow = self.flow();
                if let Some(exits) = self.loops.last_mut() {
                    exits.record(matches!(s, Stmt::Break), flow, live::Flow::join);
                }
                self.gone = true;
            }
            Stmt::Check { .. } | Stmt::LendOut(_) | Stmt::Drop(_) => {}
            Stmt::Event(event) => event.vals.iter().for_each(|e| self.expr(e)),
        }
    }
    /// Blocks only one of which runs: each starts from here, and they meet after.
    fn paths<'s>(&mut self, arms: impl ExactSizeIterator<Item = Arm<'s>>) {
        let fallthrough = arms.len() < 2;
        let start = self.flow();
        let mut end: Option<live::Flow> = None;
        for (a, proof) in arms {
            self.set_flow(start.clone());
            self.conflicts.ne.extend(proof);
            self.inner(a);
            let f = self.flow();
            end = Some(match end {
                Some(e) => e.join(f),
                None => f,
            });
        }
        let mut end = end.unwrap_or(start.clone());
        if fallthrough {
            end = end.join(start);
        }
        self.set_flow(end);
    }
    fn temp(&self, l: usize) -> bool {
        self.f
            .names
            .get(l)
            .is_none_or(|n| n.is_empty() || n.starts_with('%') || n.starts_with('$') && n != MEMO)
    }
    /// Whether `v` is a temporary the compiler made: a local, or in the file body a global.
    fn temp_var(&self, v: Var) -> bool {
        match v {
            Var::Local(l) => self.temp(l),
            Var::Global(g) => self.main && self.b.row(g).is_some_and(|r| r.temp),
        }
    }
    fn param(&self, l: usize) -> Option<usize> {
        (self.f.params.iter().position(|&(p, _)| p == l))
            .filter(|&k| k >= self.f.n_captures)
            .map(|k| k - self.f.n_captures)
    }
    /// A whole assignment replaces the previous loan. A partial write adds to it.
    fn store(&mut self, dest: Option<Var>, loan: Loan, site: u32, whole: bool) {
        let srcs = &loan.sources;
        let v = match dest {
            Some(Var::Global(g)) if self.main => Var::Global(g),
            Some(Var::Local(t)) => Var::Local(t),
            Some(Var::Global(_)) | None => {
                if let Some(s) = srcs.iter().find(|s| **s != Src::Static) {
                    self.kept(*s, "top-level state".to_string(), site);
                }
                return;
            }
        };
        // Storing a borrowed value through a cell changes part of its
        // owner's contents. The owner may itself be an enclosing cell.
        if !srcs.is_empty() {
            if let Some(owners) = self.cells.get(&v).cloned() {
                for owner in owners {
                    self.store(Some(owner), loan.clone(), site, false);
                }
            }
        }
        if self.temp_var(v) {
            self.set(v, loan, whole);
            return;
        }
        if let Var::Local(t) = v {
            if self.param(t).is_some()
                && !self.f.params.iter().any(|&(l, m)| l == t && m == Mode::Own)
            {
                if let Some(s) = srcs.iter().find(|s| **s != Src::Static) {
                    self.kept(*s, self.name(v), site);
                }
                return;
            }
        }
        let at = self
            .life
            .get(&v)
            .copied()
            .unwrap_or(Life { depth: self.depth });
        let short = srcs.iter().find(|s| match s {
            Src::Caller(_) | Src::Static => false,
            Src::Caps(Var::Local(l)) if self.param(*l).is_some() => false,
            Src::Caps(v) => self.outlived(*v, at),
            Src::Temp => true,
            Src::Local(l) => self.outlived(Var::Local(*l), at),
            Src::Global(g) => self.outlived(Var::Global(*g), at),
        });
        match short {
            Some(s) => self.kept(*s, self.name(v), site),
            None => self.set(v, loan, whole),
        }
    }
    /// Whether storage of life `at` outlives `v`.
    fn outlived(&self, v: Var, at: Life) -> bool {
        let Some(&s) = self.life.get(&v) else {
            return false;
        };
        s.depth > at.depth
    }
    fn set(&mut self, v: Var, mut loan: Loan, whole: bool) {
        // A value lives as long as itself: what its own fns capture is already its own.
        loan.sources.remove(&Src::Caps(v));
        let srcs = &loan.sources;
        let named = !matches!(v, Var::Local(t) if self.temp(t));
        if named && !srcs.is_empty() {
            let names: Vec<String> = srcs.iter().map(|s| self.src_name(*s)).collect();
            let log = self.b.log.at(&self.f.name);
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "lend.born",
                var = var_name(self.b, self.f, v),
                srcs = names.join(" "),
                whole = whole
            );
        }
        if whole {
            if srcs.is_empty() {
                if self.loans.remove(&v).is_some() {
                    let log = self.b.log.at(&self.f.name);
                    cpl_base::ev!(
                        log,
                        Own,
                        Debug,
                        "lend.dead",
                        var = var_name(self.b, self.f, v)
                    );
                }
            } else {
                self.loans.insert(v, loan);
            }
        } else if !srcs.is_empty() {
            self.loans.entry(v).or_default().merge(loan);
        }
    }
    fn ret(&mut self, srcs: Srcs, site: u32) {
        for s in srcs {
            let n = self.src_name(s);
            let m = match s {
                Src::Caps(Var::Local(l)) if self.param(l).is_some() => continue,
                Src::Caller(_) | Src::Static if self.lambda && !self.f.owned_result => {
                    self.returns_lent = true;
                    continue;
                }
                Src::Caller(_) | Src::Static if self.lambda => format!(
                    "this lambda would return a value that borrows {n}, but the fn type written \
                     for it promises an owned result; return a `.clone()`, or write the type's \
                     result as `lends`"
                ),
                Src::Static => continue,
                Src::Caller(l) if self.param(l).is_some_and(|k| self.lends_out.contains(&k)) => {
                    continue
                }
                Src::Caller(_) => format!(
                    "{} would return {n}, which the caller lends, without a `lends` clause \
                     naming it; return a `.clone()` to give back a copy",
                    self.who()
                ),
                Src::Local(_) | Src::Global(_) | Src::Caps(_) | Src::Temp => format!(
                    "{} would return a value that borrows {n}, which is gone when it \
                     returns; return a `.clone()`",
                    self.who()
                ),
            };
            self.err(site, m);
            return;
        }
    }
    fn kept(&mut self, s: Src, target: String, site: u32) {
        let m = match s {
            Src::Temp => format!(
                "{target} would keep a view of a temporary, which dies at the end of its \
                 statement; keep a `.clone()`"
            ),
            Src::Caller(_) | Src::Local(_) | Src::Global(_) | Src::Static | Src::Caps(_) => {
                format!(
                    "a value that borrows {} would be stored in {target}, which outlives it; \
                 store a `.clone()`",
                    self.src_name(s)
                )
            }
        };
        self.err(site, m);
    }
    fn expr(&mut self, e: &Expr<Ty>) {
        if e.site != 0 {
            self.near = e.site;
        }
        match &e.kind {
            EK::WalkBuild { each, .. } => self.expr(each),
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| self.expr(x)),
            EK::Inject(x) | EK::Widen(x) => {
                self.expr(x);
                self.owned_slot(x, &e.ty, e.site);
            }
            EK::MakeUnion(_, x) => self.expr(x),
            EK::Call(t, args, site) => {
                // A closure given to a plain-typed result is still held by it (R06.2).
                let made = (args.iter())
                    .any(|a| matches!(a, Arg::Value(Passed(_, x)) if caps::makes_closure(x)));
                self.args(args, made || !self.b.plain(&e.ty));
                self.conflicts.invocation(*site, Some(t), None, args);
                if let Target::Fn(f) = t {
                    let params = self.b.d.param_tys(f.decl);
                    self.cell_writes(f, args, &params, e.site);
                    self.owned_args(args, &params);
                }
            }
            EK::Intr(_, args, site) => {
                self.args(args, false);
                self.conflicts.invocation(*site, None, None, args);
            }
            EK::CallValue(g, args, site) => {
                self.expr(g);
                self.args(args, false);
                self.conflicts.invocation(*site, None, Some(g), args);
            }
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..)
            | EK::Tag(_)
            | EK::Copy(_)
            | EK::Move(_)
            | EK::Pass(..)
            | EK::AddrOf(_)
            | EK::Lent(_) => {}
        }
    }
    /// What the owned argument `x` brings with it.
    fn given(&self, x: &Expr<Ty>) -> Srcs {
        match &x.kind {
            EK::Pass(p, ..) if !self.b.plain(&x.ty) => self.held(p),
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..)
            | EK::Tag(_)
            | EK::Copy(_)
            | EK::Move(_)
            | EK::Pass(..)
            | EK::AddrOf(_)
            | EK::Lent(_)
            | EK::MakeStruct(_)
            | EK::WalkBuild { .. }
            | EK::MakeClosure(_)
            | EK::Inject(_)
            | EK::Widen(_)
            | EK::MakeUnion(..)
            | EK::Call(..)
            | EK::Intr(..)
            | EK::CallValue(..) => self.value(x),
        }
    }
    /// The arguments of a call whose result can hold what its `var` arguments borrow when `ret`.
    fn args(&mut self, args: &[Arg<Ty>], ret: bool) {
        for a in args {
            let Arg::Value(Passed(mode, x)) = a else {
                continue;
            };
            self.expr(x);
            if *mode != ByValue::Own {
                continue;
            }
            self.moved_out(x, x.site);
            let srcs = self.given(x);
            let site = x.site;
            // A callee keeps an owned value only in what it writes or returns, so a borrowing
            // one stores into each place lent to it (R8): `a.push(by(x))` makes `a` borrow `by`,
            // and `Some(x)` borrows what `x` does (R05.7.2).
            let into: Vec<&Place<Ty>> = (args.iter())
                .filter_map(|a| if let Arg::Lend(p) = a { Some(p) } else { None })
                .collect();
            if srcs.iter().all(|s| *s == Src::Static) {
                continue;
            }
            if into.is_empty() && !ret {
                let s = *srcs
                    .iter()
                    .find(|s| **s != Src::Static)
                    .expect("checked above");
                let m = format!(
                    "this parameter takes ownership, but the value borrows {}; pass a `.clone()`",
                    self.src_name(s)
                );
                self.err(site, m);
            }
            for p in into {
                self.store_arg(p, a, &srcs, site);
            }
        }
    }
    fn store_arg(&mut self, p: &Place<Ty>, a: &Arg<Ty>, srcs: &Srcs, site: u32) {
        let loan = self.loan_from_args(srcs.clone(), false, std::slice::from_ref(a));
        self.store(root(self.b, p), loan, site, false);
    }
    fn sources(&self, v: Var) -> Srcs {
        self.loans
            .get(&v)
            .map(|loan| loan.sources.clone())
            .unwrap_or_default()
    }
    /// What the value stored at `p` borrows.
    fn held(&self, p: &Place<Ty>) -> Srcs {
        match root(self.b, p) {
            Some(v @ Var::Local(_)) => self.sources(v),
            Some(v @ Var::Global(_)) if self.main => self.sources(v),
            // Top-level state seen from a fn outlives the fn's every value.
            Some(Var::Global(_)) => BTreeSet::from([Src::Static]),
            None => Srcs::new(),
        }
    }
    /// What a view of the place `p` borrows: what `p` itself borrows, or else `p`.
    fn view(&self, p: &Place<Ty>) -> Srcs {
        let held = self.held(p);
        if !held.is_empty() {
            return held;
        }
        let s = match root(self.b, p) {
            Some(Var::Local(l)) if self.temp(l) && self.f.temps.get(l) != Some(&false) => Src::Temp,
            Some(Var::Local(l)) if self.param(l).is_some() => Src::Caller(l),
            Some(Var::Local(l)) => Src::Local(l),
            Some(Var::Global(g)) if self.main => Src::Global(g),
            Some(Var::Global(_)) | None => Src::Static,
        };
        BTreeSet::from([s])
    }
    /// What the value of `e` borrows.
    fn value(&self, e: &Expr<Ty>) -> Srcs {
        // A fn value names what its closure captures in place, though its type is plain (R06.2):
        // one read from a read parameter lends it, one from a local holds what it captured.
        let fns = matches!(e.ty, Ty::Fn(..));
        if self.b.plain(&e.ty) && !caps::makes_closure(e) && !fns {
            return self.plain_lends(e);
        }
        match &e.kind {
            EK::WalkBuild { each, .. } => self.value(each),
            EK::Copy(p) | EK::Pass(p, ..) if fns && self.param_of(p).is_some() => {
                BTreeSet::from([Src::Caps(Var::Local(self.param_of(p).expect("checked")))])
            }
            // A parameter slot of a returned struct holds what the parameter holds.
            // A heap read of a parameter the caller lends is a lend of it: no silent copy (R05.3.5).
            EK::Copy(p) if self.lent_root(p) => self.view(p),
            // Lending an owned field creates a loan of the record itself.
            // A field already lent relays the record's existing loans.
            EK::Lent(Place::Field(base, _)) if matches!(e.ty, Ty::Lent(_)) => {
                if let Place::Local(l) = **base {
                    if crate::lend::has_marks(&self.f.locals[l]) {
                        return self.held(base);
                    }
                }
                self.view(base)
            }
            EK::Copy(p) | EK::Move(p) | EK::Lent(p) => self.held(p),
            // What `p op= e` or `(a, b) = (b, a)` reads is copied before any place is written
            // (R01.6.4): owned, unless a read lend's no-silent-copy rule applies (R05.3.5).
            EK::Pass(p, false, _) if self.copy_of(p) => self.copied(p),
            EK::Pass(p @ Place::Local(..), false, _) if self.mut_root(p) => self.held(p),
            // A whole binding passed on moves (or re-lends) what it holds; top-level code's
            // globals are its locals.
            EK::Pass(p @ Place::Local(..), ..) if !self.lent_root(p) => self.held(p),
            EK::Pass(p @ Place::Global(..), ..) if self.main => self.held(p),
            EK::Pass(p, ..) | EK::AddrOf(p) => self.view(p),
            EK::MakeStruct(xs) => xs.iter().flat_map(|x| self.value(x)).collect(),
            // A closure's lent capture points at the captured variable, which it reads in place
            // at each call: it may change between uses (R05.10.14).
            EK::MakeClosure(xs) => (xs.iter())
                .flat_map(|x| self.captured(x))
                .chain(self.lent_globals(&e.ty))
                .collect(),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.value(x),
            EK::CallValue(g, args, _) if self.lends_fn(&g.ty) => self.lent_call(g, args),
            EK::Call(t @ (Target::Fn(_) | Target::Trait { .. }), args, _) => {
                let Some(f) = self.decl(t) else {
                    return Srcs::new();
                };
                // A generator value holds what it walks (R05.7.3).
                if self.b.d.generator(f) {
                    self.lent_by(&(0..args.len()).collect(), args)
                } else if self.b.d.declares_lends(f) {
                    self.lent_by(&self.b.d.lends(f), args)
                } else {
                    self.called(args, &e.ty)
                }
            }
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..)
            | EK::Tag(_)
            | EK::Intr(..)
            | EK::CallValue(..)
            | EK::Call(..) => Srcs::new(),
        }
    }
    /// What closure capture `x` holds: a lent one points at the captured variable.
    fn captured(&self, x: &Expr<Ty>) -> Srcs {
        match &x.kind {
            EK::Lent(p) | EK::AddrOf(p) => self.capture(p),
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..)
            | EK::Tag(_)
            | EK::Copy(_)
            | EK::Move(_)
            | EK::Pass(..)
            | EK::MakeStruct(_)
            | EK::WalkBuild { .. }
            | EK::MakeClosure(_)
            | EK::Inject(_)
            | EK::Widen(_)
            | EK::MakeUnion(..)
            | EK::Call(..)
            | EK::Intr(..)
            | EK::CallValue(..) => self.value(x),
        }
    }
    /// What a call's result borrows when it lends from the arguments at `from`.
    fn lent_by(&self, from: &BTreeSet<usize>, args: &[Arg<Ty>]) -> Srcs {
        (args.iter().enumerate())
            .filter(|(k, _)| from.contains(k))
            .flat_map(|(_, a)| match a {
                Arg::View(p) | Arg::Lend(p) => self.view(p),
                Arg::Value(Passed(_, x)) => {
                    // A lent argument (`by(self[k])`) borrows the place it names.
                    if let EK::Copy(p)
                    | EK::Move(p)
                    | EK::Pass(p, ..)
                    | EK::Lent(p)
                    | EK::AddrOf(p) = &x.kind
                    {
                        return self.view(p);
                    }
                    if self.b.plain(&x.ty) {
                        return Srcs::new();
                    }
                    let v = self.value(x);
                    if v.is_empty() {
                        BTreeSet::from([Src::Temp])
                    } else {
                        v
                    }
                }
            })
            .collect()
    }
    /// A generator declared `yields lends T` lends each item from what it walks.
    fn yields_lent(&self, t: &Target<Ty>, args: &[Arg<Ty>]) -> Option<Srcs> {
        let f = self.decl(t)?;
        if !self.b.d.generator(f) || !self.b.d.declares_lends(f) {
            return None;
        }
        Some(self.lent_by(&self.b.d.lends(f), args))
    }
    /// The body of a walk or a lender, with what it lends held for the whole body.
    /// What a walk or lender with arguments `args` keeps lent, and what of it for writing.
    fn walk(&self, srcs: &Srcs, (cell, bound): (bool, bool), args: &[Arg<Ty>]) -> live::Walk {
        let at = self.walked(srcs, cell, args);
        let lent: Vec<Var> = (args.iter())
            .filter_map(|a| match a {
                Arg::Lend(p) => root(self.b, p),
                Arg::View(_) | Arg::Value(_) => None,
            })
            .collect();
        let writes = (at.iter())
            .filter(|q| lent.contains(&q.var))
            .cloned()
            .collect();
        live::Walk {
            at,
            cell,
            bound,
            writes,
        }
    }
    fn walk_body(&mut self, w: live::Walk, body: &Vec<Stmt<Ty>>) {
        let cell = w.cell;
        self.walks.push(w);
        if cell {
            self.inner(body);
        } else {
            self.turns(&self.scoped(&[body]), body, &[]);
        }
        self.walks.pop();
    }
    /// What a value moved into a `var` parameter borrows: what a parameter the caller
    /// lends borrows stays borrowed.
    /// The declaration whose signature a call to `t` follows: the fn, or the trait's method.
    fn decl(&self, t: &Target<Ty>) -> Option<FnId> {
        self.b.decl_of(t)
    }
    fn name(&self, v: Var) -> String {
        super::var_name(self.b, self.f, v)
    }
    fn src_name(&self, s: Src) -> String {
        match s {
            Src::Local(l) if self.temp(l) => "a local temporary".to_string(),
            Src::Caller(l) | Src::Local(l) => self.name(Var::Local(l)),
            Src::Global(g) => self.name(Var::Global(g)),
            Src::Temp => "a temporary".to_string(),
            Src::Static => "top-level state".to_string(),
            Src::Caps(v @ Var::Local(l)) if self.param(l).is_some() => {
                format!("what {} captures", self.name(v))
            }
            Src::Caps(v) => self.name(v),
        }
    }
    fn who(&self) -> String {
        match self.f.key {
            FuncKey::Lambda(_) => "this lambda".to_string(),
            FuncKey::Decl(_)
            | FuncKey::Ctx(..)
            | FuncKey::Lent(..)
            | FuncKey::Main
            | FuncKey::Case
            | FuncKey::Const(_) => format!("`{}`", self.f.name),
        }
    }
    fn err(&mut self, site: u32, m: String) {
        let site = if site == 0 { self.near } else { site };
        let m = Msg::verdict(codes::LENT_ESCAPES, m);
        let at = self.f.sites.get(site as usize).cloned();
        let m = at.map_or(m.clone(), |at| Msg::at(at, m));
        if !self.errors.contains(&m) {
            self.errors.push(m);
        }
    }
}
