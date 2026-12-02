//! Keeping a lent value (R05.7). Every value carries the sources it borrows from: a read
//! parameter (lent by the caller), a local it views, a temporary, or top-level state. A value
//! may be stored only where every source outlives the storage, returned only from parameters
//! the signature's `lends` names, and never given to a parameter that takes ownership.
use super::{intr_modes, modes, root, Var};
use crate::generic::Bodies;
use crate::shape::Shape;
use cpl_diag::codes;
use cpl_next_base::msg::Msg;
use cpl_next_ir::ir::{Arg, Expr, Func, FuncKey, Mode, Place, Stmt, Target, EK};
use cpl_next_ty::ty::{FnId, Ty};
use std::collections::{BTreeMap, BTreeSet};

mod fn_lends;
mod live;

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
}

type Srcs = BTreeSet<Src>;

/// When storage dies: the block depth it was declared at, then the order of declaration
/// (a later declaration in the same block dies first).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Life {
    depth: usize,
    birth: usize,
}

pub(super) struct Keep<'a> {
    b: &'a Bodies<'a>,
    /// This body's index in `b`.
    at: usize,
    f: &'a Func<Ty>,
    /// Whether this is the file body, whose top-level variables are its own locals.
    main: bool,
    depth: usize,
    births: usize,
    life: BTreeMap<Var, Life>,
    /// What each variable's value borrows from; absent when it borrows nothing.
    from: BTreeMap<Var, Srcs>,
    /// The parameter positions the signature's `lends` names.
    lends_out: BTreeSet<usize>,
    /// Whether this is a lambda, whose result may borrow what it uses (R05.10.18).
    lambda: bool,
    /// Whether this lambda returns a value borrowing its captures, read parameters or
    /// top-level state.
    returns_lent: bool,
    /// How many lambda checks this one sits inside.
    nest: u8,
    near: u32,
    /// Writes to sources of lent values, by the value, not yet followed by its use.
    pending: BTreeMap<Var, Vec<live::Wrote>>,
    /// What the walks around this point lend for their whole body, and whether each is a
    /// lender's cell rather than a loop.
    walks: Vec<live::Walk>,
    /// The places each lent value views, where its making shows them.
    views: BTreeMap<Var, Vec<crate::check::conflicts::Pl>>,
    /// How often each variable is named or bound in the body.
    seen: BTreeMap<Var, usize>,
    /// Whether this path has returned.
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
            at: i,
            f,
            main: matches!(f.key, FuncKey::Main),
            depth: 0,
            births: 0,
            life: BTreeMap::new(),
            from: BTreeMap::new(),
            lends_out,
            lambda: matches!(f.key, FuncKey::Lambda(_)),
            returns_lent: false,
            nest: 0,
            near: 0,
            pending: BTreeMap::new(),
            walks: Vec::new(),
            views: BTreeMap::new(),
            seen: live::occurrences(b, &[&f.body]),
            gone: false,
            errors: Vec::new(),
        };
        for (n, &(l, m)) in f.params.iter().enumerate() {
            k.life.insert(Var::Local(l), Life { depth: 0, birth: 0 });
            if n < f.n_captures || m == Mode::Read {
                k.from
                    .insert(Var::Local(l), BTreeSet::from([Src::Caller(l)]));
            }
        }
        k
    }
    pub(super) fn run(&mut self) {
        let f = self.f;
        self.block(&f.body);
    }
    fn block(&mut self, b: &[Stmt<Ty>]) {
        b.iter().for_each(|s| self.stmt(s));
    }
    fn inner(&mut self, b: &[Stmt<Ty>]) {
        self.depth += 1;
        self.block(b);
        self.depth -= 1;
    }
    fn born(&mut self, v: Var, depth: usize) -> Life {
        self.births += 1;
        let l = Life {
            depth,
            birth: self.births,
        };
        *self.life.entry(v).or_insert(l)
    }
    fn stmt(&mut self, s: &Stmt<Ty>) {
        self.live(s);
        match s {
            Stmt::Let(l, e) => {
                self.expr(e);
                let srcs = self.value(e);
                self.born(Var::Local(*l), self.depth);
                self.store(&Place::Local(*l), srcs, e.site);
            }
            Stmt::Assign(p, e) => {
                self.expr(e);
                let srcs = self.value(e);
                if let (true, Some(Var::Global(g))) = (self.main, root(self.b, p)) {
                    self.born(Var::Global(g), 0);
                }
                self.store(p, srcs, e.site);
            }
            Stmt::Return(Some(e)) => {
                self.expr(e);
                let srcs = self.value(e);
                self.ret(srcs, e.site);
                self.gone = true;
            }
            Stmt::Yield(e) | Stmt::Expr(e) | Stmt::Fact(e) => self.expr(e),
            Stmt::If(c, a, b) => {
                self.expr(c);
                self.paths(&[a, b]);
            }
            Stmt::Switch(c, arms) => {
                self.expr(c);
                self.paths(&arms.iter().collect::<Vec<_>>());
            }
            Stmt::Loop(body, step, _) => {
                let scoped = self.scoped(&[body, step]);
                self.turns(&scoped, |k| {
                    k.inner(body);
                    k.inner(step);
                });
            }
            Stmt::Region {
                target,
                args,
                body,
                var,
                lend,
                site,
                ..
            } => {
                self.near = *site;
                self.args(args, &[], false);
                let v = Var::Local(*var);
                self.born(v, self.depth + 1);
                // A plain item is a copy: it borrows nothing (R05.9.2).
                let ty = &self.f.locals[*var];
                let srcs = if self.b.plain(ty) && !matches!(ty, Ty::Fn(..)) {
                    Srcs::new()
                } else if *lend {
                    self.lender(target, args)
                } else {
                    self.yields_lent(target, args).unwrap_or_default()
                };
                if !srcs.is_empty() {
                    self.from.insert(v, srcs);
                }
                let walked = self.lent_by(&(0..args.len()).collect(), args);
                let w = self.walk(&walked, *lend, args);
                self.walk_body(w, body);
            }
            Stmt::Return(None) => self.gone = true,
            Stmt::Break
            | Stmt::Continue
            | Stmt::Check { .. }
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Event(_) => {}
        }
    }
    /// Blocks only one of which runs: each starts from here, and they meet after.
    fn paths(&mut self, arms: &[&Vec<Stmt<Ty>>]) {
        let start = self.flow();
        let mut end: Option<live::Flow> = None;
        for a in arms {
            self.set_flow(start.clone());
            self.inner(a);
            let f = self.flow();
            end = Some(match end {
                Some(e) => e.join(f),
                None => f,
            });
        }
        let mut end = end.unwrap_or(start.clone());
        if arms.len() < 2 {
            end = end.join(start);
        }
        self.set_flow(end);
    }
    /// A body that runs any number of times: twice, so what one turn leaves meets the next.
    /// A variable in `scoped` lives within one turn, so what it borrows ends with it.
    fn turns(&mut self, scoped: &[Var], mut run: impl FnMut(&mut Self)) {
        let start = self.flow();
        self.set_flow(start.clone());
        run(self);
        self.end_turn(scoped);
        let once = self.flow();
        self.set_flow(start.clone().join(once));
        run(self);
        self.end_turn(scoped);
        let twice = self.flow();
        let mut end = start.join(twice);
        end.gone = false;
        self.set_flow(end);
    }
    fn end_turn(&mut self, scoped: &[Var]) {
        for v in scoped {
            self.pending.remove(v);
            self.from.remove(v);
            self.views.remove(v);
        }
    }
    fn temp(&self, l: usize) -> bool {
        self.f
            .names
            .get(l)
            .is_none_or(|n| n.is_empty() || n.starts_with('%') || n.starts_with('$') && n != MEMO)
    }
    fn param(&self, l: usize) -> Option<usize> {
        (self.f.params.iter().position(|&(p, _)| p == l))
            .filter(|&k| k >= self.f.n_captures)
            .map(|k| k - self.f.n_captures)
    }
    /// `p = <a value borrowing srcs>`.
    fn store(&mut self, p: &Place<Ty>, srcs: Srcs, site: u32) {
        let whole = matches!(p, Place::Local(_) | Place::Global(_));
        self.store_as(p, srcs, site, whole)
    }
    /// A store into `p` that replaces what it borrows when `whole`, else adds to it.
    fn store_as(&mut self, p: &Place<Ty>, srcs: Srcs, site: u32, whole: bool) {
        let v = match root(self.b, p) {
            Some(Var::Global(g)) if self.main => Var::Global(g),
            Some(Var::Local(t)) => Var::Local(t),
            Some(Var::Global(_)) | None => {
                if let Some(s) = srcs.iter().find(|s| **s != Src::Static) {
                    self.kept(*s, "top-level state".to_string(), site);
                }
                return;
            }
        };
        if let Var::Local(t) = v {
            if self.temp(t) {
                self.set(v, srcs, whole);
                return;
            }
            if self.param(t).is_some()
                && !self.f.params.iter().any(|&(l, m)| l == t && m == Mode::Own)
            {
                if let Some(s) = srcs.iter().find(|s| **s != Src::Static) {
                    self.kept(*s, self.name(v), site);
                }
                return;
            }
        }
        let at = self.life.get(&v).copied().unwrap_or(Life {
            depth: self.depth,
            birth: 0,
        });
        let short = srcs.iter().find(|s| match s {
            Src::Caller(_) | Src::Static => false,
            Src::Temp => true,
            Src::Local(l) => self.outlived(Var::Local(*l), at),
            Src::Global(g) => self.outlived(Var::Global(*g), at),
        });
        match short {
            Some(s) => self.kept(*s, self.name(v), site),
            None => self.set(v, srcs, whole),
        }
    }
    /// Whether storage of life `at` outlives `v`.
    fn outlived(&self, v: Var, at: Life) -> bool {
        let Some(&s) = self.life.get(&v) else {
            return false;
        };
        s.depth > at.depth || (s.depth == at.depth && s.birth > at.birth)
    }
    fn set(&mut self, v: Var, srcs: Srcs, whole: bool) {
        if whole {
            if srcs.is_empty() {
                self.from.remove(&v);
            } else {
                self.from.insert(v, srcs);
            }
        } else if !srcs.is_empty() {
            self.from.entry(v).or_default().extend(srcs);
        }
    }
    fn ret(&mut self, srcs: Srcs, site: u32) {
        for s in srcs {
            let n = self.src_name(s);
            let m = match s {
                Src::Caller(_) | Src::Static if self.lambda => {
                    self.returns_lent = true;
                    continue;
                }
                Src::Static => continue,
                Src::Caller(l) if self.param(l).is_some_and(|k| self.lends_out.contains(&k)) => {
                    continue
                }
                Src::Caller(_) => format!(
                    "{} would return {n}, which the caller lends, without a `lends` clause \
                     naming it; return a `.clone()` to give back a copy",
                    self.who()
                ),
                Src::Local(_) | Src::Global(_) | Src::Temp => format!(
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
            Src::Caller(_) | Src::Local(_) | Src::Global(_) | Src::Static => format!(
                "a value that borrows {} would be stored in {target}, which outlives it; \
                 store a `.clone()`",
                self.src_name(s)
            ),
        };
        self.err(site, m);
    }
    fn expr(&mut self, e: &Expr<Ty>) {
        if e.site != 0 {
            self.near = e.site;
        }
        match &e.kind {
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| self.expr(x)),
            EK::Inject(x) => {
                self.expr(x);
                self.owned_slot(x, &e.ty, e.site);
            }
            EK::Widen(x) | EK::MakeUnion(_, x) => self.expr(x),
            EK::Call(t, args, _) => {
                let ms = modes(self.b, t);
                // A closure given to a plain-typed result is still held by it (R06.2).
                let made = (args.iter()).any(|a| matches!(a, Arg::Value(x) if makes_closure(x)));
                self.args(args, &ms, made || !self.b.plain(&e.ty));
                self.owned_args(t, args);
            }
            EK::Intr(i, args, _) => self.args(args, &intr_modes(*i, args.len()), false),
            EK::CallValue(_, args, _) => self.args(args, &[], false),
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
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
    fn args(&mut self, args: &[Arg<Ty>], ms: &[Mode], ret: bool) {
        for (k, a) in args.iter().enumerate() {
            let owns = ms.get(k) == Some(&Mode::Own);
            let (srcs, site) = match a {
                Arg::Value(x) => {
                    self.expr(x);
                    if !owns {
                        continue;
                    }
                    self.moved_out(x, x.site);
                    (self.given(x), x.site)
                }
                // A place viewed where the callee takes ownership: the value stays the source's.
                Arg::View(p) if owns => (self.view(p), self.near),
                Arg::View(_) | Arg::Lend(_) => continue,
            };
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
                self.store_as(p, srcs.clone(), site, false);
            }
        }
    }
    /// What the value stored at `p` borrows.
    fn held(&self, p: &Place<Ty>) -> Srcs {
        match root(self.b, p) {
            Some(v @ Var::Local(_)) => self.from.get(&v).cloned().unwrap_or_default(),
            Some(v @ Var::Global(_)) if self.main => self.from.get(&v).cloned().unwrap_or_default(),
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
            Some(Var::Local(l)) if self.temp(l) => Src::Temp,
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
        if self.b.plain(&e.ty) && !makes_closure(e) && !matches!(e.ty, Ty::Fn(..)) {
            return Srcs::new();
        }
        match &e.kind {
            // A parameter slot of a returned struct holds what the parameter holds.
            // A heap read of a parameter the caller lends is a lend of it: no silent copy (R05.3.5).
            EK::Copy(p) if self.lent_root(p) => self.view(p),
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
            // A closure's lent capture points at the captured variable.
            EK::MakeClosure(xs) => (xs.iter())
                .flat_map(|x| match &x.kind {
                    EK::Lent(p) => self.view(p),
                    EK::Int(_)
                    | EK::TypeValue(_)
                    | EK::F64(_)
                    | EK::Bool(_)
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
                    | EK::MakeStruct(_)
                    | EK::MakeClosure(_)
                    | EK::Inject(_)
                    | EK::Widen(_)
                    | EK::MakeUnion(..)
                    | EK::Call(..)
                    | EK::Intr(..)
                    | EK::CallValue(..) => self.value(x),
                })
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
                    self.moved_in(&modes(self.b, t), args)
                }
            }
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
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
    /// What a call's result borrows when it lends from the arguments at `from`.
    fn lent_by(&self, from: &BTreeSet<usize>, args: &[Arg<Ty>]) -> Srcs {
        (args.iter().enumerate())
            .filter(|(k, _)| from.contains(k))
            .flat_map(|(_, a)| match a {
                Arg::View(p) | Arg::Lend(p) => self.view(p),
                Arg::Value(x) => {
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
    /// The place a lender (a `lends` place access) hands out lives inside what it lends from:
    /// the parameters its `lends` names, or else every argument it borrows.
    fn lender(&self, t: &Target<Ty>, args: &[Arg<Ty>]) -> Srcs {
        let from = match self.decl(t) {
            Some(f) if self.b.d.declares_lends(f) => self.b.d.lends(f),
            Some(_) | None => (0..args.len()).collect(),
        };
        self.lent_by(&from, args)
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
    fn walk(&self, srcs: &Srcs, cell: bool, args: &[Arg<Ty>]) -> live::Walk {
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
        live::Walk { at, cell, writes }
    }
    fn walk_body(&mut self, w: live::Walk, body: &Vec<Stmt<Ty>>) {
        let scoped = self.scoped(&[body]);
        self.walks.push(w);
        self.turns(&scoped, |k| k.inner(body));
        self.walks.pop();
    }
    /// Whether `p` is reached through a parameter the caller lends rather than gives.
    fn lent_root(&self, p: &Place<Ty>) -> bool {
        matches!(root(self.b, p), Some(Var::Local(t)) if self.param(t).is_some()
            && !self.f.params.iter().any(|&(l, m)| l == t && m == Mode::Own))
    }
    /// Whether an owned `pass p` is a copy: `p` is a cell or the checker's temporary, not a
    /// binding passed on whole, and no read lend's no-silent-copy rule applies (R05.3.5).
    fn copy_of(&self, p: &Place<Ty>) -> bool {
        let binding = match p {
            Place::Local(l) => !self.temp(*l),
            Place::Global(_) | Place::Named(_) => true,
            Place::Field(..)
            | Place::Variant(..)
            | Place::Deref(_)
            | Place::Slot(..)
            | Place::Through(_) => false,
        };
        !binding && (self.mut_root(p) || !self.lent_root(p))
    }
    /// What a copy of `p` borrows: what the places it views hold, not those places (R01.6.4).
    fn copied(&self, p: &Place<Ty>) -> Srcs {
        let of = |v: Var| self.from.get(&v).cloned().unwrap_or_default();
        (self.held(p).into_iter())
            .flat_map(|s| match s {
                Src::Local(l) => of(Var::Local(l)),
                Src::Global(g) => of(Var::Global(g)),
                Src::Temp => Srcs::new(),
                Src::Caller(_) | Src::Static => BTreeSet::from([s]),
            })
            .collect()
    }
    /// Whether `p` is reached through a `mut` parameter.
    fn mut_root(&self, p: &Place<Ty>) -> bool {
        matches!(root(self.b, p), Some(Var::Local(t))
            if self.f.params.iter().any(|&(l, m)| l == t && m == Mode::Mut))
    }
    /// What a value moved into a `var` parameter borrows: what a parameter the caller
    /// lends borrows stays borrowed.
    fn moved(&self, x: &Expr<Ty>) -> Srcs {
        if let EK::Pass(p, ..) | EK::Copy(p) | EK::Move(p) = &x.kind {
            if self.lent_root(p) {
                return self.view(p);
            }
        }
        self.given(x)
    }
    /// What the `var` arguments of a call borrow, which its result may hold (R05.7.2).
    fn moved_in(&self, ms: &[Mode], args: &[Arg<Ty>]) -> Srcs {
        (args.iter().zip(ms))
            .filter(|(_, m)| **m == Mode::Own)
            .flat_map(|(a, _)| match a {
                Arg::Value(x) => self.moved(x),
                Arg::View(p) => self.view(p),
                Arg::Lend(_) => Srcs::new(),
            })
            .filter(|s| *s != Src::Static)
            .collect()
    }
    /// The declaration whose signature a call to `t` follows: the fn, or the trait's method.
    fn decl(&self, t: &Target<Ty>) -> Option<FnId> {
        match t {
            Target::Fn(r) => Some(r.decl),
            Target::Trait { tr, method, .. } => self.b.d.trait_method(*tr, *method),
            Target::Case | Target::Inst(_) | Target::Value(_) => None,
        }
    }
    fn name(&self, v: Var) -> String {
        super::var_name(self.b, self.f, v)
    }
    fn src_name(&self, s: Src) -> String {
        match s {
            Src::Caller(l) | Src::Local(l) => self.name(Var::Local(l)),
            Src::Global(g) => self.name(Var::Global(g)),
            Src::Temp => "a temporary".to_string(),
            Src::Static => "top-level state".to_string(),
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

fn makes_closure(e: &Expr<Ty>) -> bool {
    match &e.kind {
        EK::MakeClosure(_) => true,
        EK::MakeStruct(xs) => xs.iter().any(makes_closure),
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => makes_closure(x),
        EK::Int(_)
        | EK::TypeValue(_)
        | EK::F64(_)
        | EK::Bool(_)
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
        | EK::Call(..)
        | EK::Intr(..)
        | EK::CallValue(..) => false,
    }
}
