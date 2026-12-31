//! The stage contracts, executable (contracts 4 to 6): what a fn's IR promises at each stage,
//! checked. Each check gives what the fn breaks, so a stage that breaks its contract fails
//! where it ran, not later in a backend. The pipeline runs them after every stage in a debug
//! build, which the programs test runs.
use crate::ir::Proved;
use crate::ir::*;
use crate::msg::Msg;
use crate::prog::CTy;
use crate::ty::{params_in, ConstArg, End, SetTy, Ty};

/// What a call site may assume of the instance it calls: whether it is an operator
/// (`Func::fast`), and which of its params it views (`Func::views`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Callee {
    pub fast: bool,
    pub views: Vec<bool>,
    /// What a message calls it (`Func::shown`).
    pub shown: String,
}

/// The types the verifier reads across a call edge, independent of the callee's body.
#[derive(Clone, PartialEq)]
pub struct Signature<T> {
    params: Vec<Option<T>>,
    ret: T,
    shown: String,
}
impl<T: IrStage + Clone> Signature<T> {
    pub fn of(f: &Func<T>) -> Self {
        Self {
            params: f
                .params
                .iter()
                .map(|&(l, _)| f.locals.get(l).cloned())
                .collect(),
            ret: f.ret.clone(),
            shown: f.shown.clone(),
        }
    }
}

/// Each instance of `fs` as a callee.
pub fn callees<T: IrStage>(fs: &[Func<T>]) -> Vec<Callee> {
    (fs.iter())
        .map(|f| Callee {
            fast: f.fast.is_some(),
            views: f.views.clone(),
            shown: f.shown.clone(),
        })
        .collect()
}

/// The stage a fn's IR is in, in the order they run.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Stage {
    /// As lowered (contract 4): its types solved, no lend, copy or drop chosen yet, and a call
    /// the whole of a statement's value, so expressions are pure; until the optional passes.
    Generic,
    /// As link made it (contract 5): every call names an instance.
    Instances,
    /// After ownership (contract 5's raw IR): every passed place settled.
    Raw,
    /// Canonical (contract 6): a fn value is called through its set's instances.
    Canonical,
    /// After the optional passes (contract 6).
    Optimized,
}

/// Declares the verifier's rules: each a variant, its stable id and what it forbids. One
/// list, so a rule cannot exist without its id, and `verify::tests`' fixture match, which has
/// no wildcard, cannot compile until a new rule has an IR built to break it.
macro_rules! rules {
    ($($(#[doc = $doc:literal])* $name:ident = $id:literal,)*) => {
        /// A rule of a stage's contract the verifier checks; every fault names one.
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
        pub enum Rule {
            $($(#[doc = $doc])* $name,)*
        }

        impl Rule {
            pub const ALL: &'static [Rule] = &[$(Rule::$name,)*];

            /// The id a fault's message ends with: `[read-before-set]`.
            pub fn id(self) -> &'static str {
                match self {
                    $(Rule::$name => $id,)*
                }
            }
        }
    };
}

rules! {
    /// A type the stage may not hold: an unsolved variable, a lend before ownership.
    TypeForbidden = "type-forbidden",
    /// A local past the fn's locals.
    LocalUnknown = "local-unknown",
    /// A site past the fn's sites.
    SiteUnknown = "site-unknown",
    /// More captures than params.
    CapturesOverParams = "captures-over-params",
    /// A frame releasing a param its caller lent or it views.
    ReleasesLentParam = "releases-lent-param",
    /// A drop, view or lend before ownership chose it.
    EarlyOwnership = "early-ownership",
    /// A return of a value not of the fn's result type, between instances.
    ReturnType = "return-type",
    /// A `break` or `continue` outside a loop or a region's body.
    StrayBreak = "stray-break",
    /// A passed place ownership left unsettled.
    UnsettledPass = "unsettled-pass",
    /// A call inside an expression before the optional passes; an operator's aside.
    NestedCall = "nested-call",
    /// A fn value called in canonical IR, not its set's instances.
    ValueCall = "value-call",
    /// A value parameter's read left for an instance.
    ValueParamRead = "value-param-read",
    /// A view given to a param its callee owns.
    ViewToOwner = "view-to-owner",
    /// An argument not of the type of the param it fills.
    ArgumentType = "argument-type",
    /// A call typed other than its callee's result.
    ResultType = "result-type",
    /// A call after link that names no instance.
    UnlinkedCall = "unlinked-call",
    /// An instance called before link made instances.
    EarlyInstance = "early-instance",
    /// An instance past the program's instances.
    InstanceUnknown = "instance-unknown",
    /// A local read before it is set.
    ReadBeforeSet = "read-before-set",
    /// A global past the program's globals.
    GlobalUnknown = "global-unknown",
    /// A library const after link that link gave no global.
    UnnumberedConst = "unnumbered-const",
    /// A check the optional passes left out with no fact proving it (`accounted`).
    UnprovedCheck = "unproved-check",
    /// A local read after a `move` or `drop` released it, before it is set again.
    ReadAfterRelease = "read-after-release",
}

/// What a type in a fn's IR may not be at a stage.
pub trait StageTy: crate::ir::IrStage {
    fn wrong(&self, stage: Stage) -> Option<&'static str>;

    /// An error type, which a program that checked clean should not hold but does today
    /// (`error_typed`).
    fn error(&self) -> bool {
        false
    }

    /// The type as `error_typed` names it.
    fn shown(&self) -> String {
        String::new()
    }
}

impl StageTy for Ty {
    fn wrong(&self, _: Stage) -> Option<&'static str> {
        let set = |s: &SetTy| matches!(s, SetTy::Var(_)).then_some("an unsolved set variable");
        match self {
            Ty::Var(_) => Some("an unsolved type variable"),
            Ty::Const(ConstArg::At(_)) => Some("a constant argument check did not evaluate"),
            Ty::Lent(_) | Ty::Ref(_) => Some("a lend or reference chosen before ownership"),
            Ty::Raw(t) | Ty::Mut(t) | Ty::Lends(t) | Ty::RangeTo(t, ..) => t.wrong(Stage::Generic),
            Ty::RangeEnds { lo, hi, .. } => {
                let ends = [lo, hi].map(|e| match e {
                    End::Of(t) => Some(&**t),
                    End::Lit(_) | End::Global { .. } => None,
                });
                let global = [lo, hi].iter().any(|e| matches!(e, End::Global { .. }));
                let mut ps = std::collections::BTreeSet::new();
                ends.iter().flatten().for_each(|t| params_in(t, &mut ps));
                if ps.is_empty() && !global {
                    return Some("a range whose ends are known values, not made `Range`");
                }
                ends.iter().flatten().find_map(|t| t.wrong(Stage::Generic))
            }
            Ty::Struct(_, ts, ss) => (ts.iter().find_map(|t| t.wrong(Stage::Generic)))
                .or_else(|| ss.iter().find_map(set)),
            Ty::Fn(ps, r, s) => (ps.iter().chain([&**r]))
                .find_map(|t| t.wrong(Stage::Generic))
                .or_else(|| set(s)),
            _ => None,
        }
    }
}

/// A type parameter or set variable has no `CTy`: an instance's types are concrete by theirs.
impl StageTy for CTy {
    fn wrong(&self, _: Stage) -> Option<&'static str> {
        None
    }

    fn shown(&self) -> String {
        format!("{self:?}")
    }

    fn error(&self) -> bool {
        match self {
            CTy::Error => true,
            CTy::Raw(t) | CTy::Ref(t) | CTy::Lent(t) => t.error(),
            CTy::Struct(_, ts, _) => ts.iter().any(CTy::error),
            CTy::Fn(ps, r, _) => ps.iter().chain([&**r]).any(CTy::error),
            _ => false,
        }
    }
}

/// What `f` breaks of `stage`'s contract, where `callees` are the program's instances as a
/// call sees them, and the program has `globals` globals:
/// its locals, globals, instances and sites exist, a local is set before it is read (a drop
/// of a local releases what it holds, if anything), `break` is in a loop or a region's body,
/// and each stage's own promises above.
pub fn check<T: StageTy + PartialEq + std::fmt::Debug>(
    f: &Func<T>,
    stage: Stage,
    callees: &[Callee],
    globals: usize,
) -> Vec<String> {
    walk(f, stage, callees, globals)
        .out
        .into_iter()
        .map(|(_, s)| s)
        .collect()
}

/// The rules `f` breaks at `stage`, each once per fault, `insts` the instances its calls
/// name when their params are to be checked: what `ir.seeded-invalid` compares.
pub fn broken<T: StageTy + Clone + PartialEq + std::fmt::Debug>(
    f: &Func<T>,
    stage: Stage,
    callees: &[Callee],
    globals: usize,
    insts: &[Func<T>],
) -> Vec<Rule> {
    let sigs: Vec<_> = insts.iter().map(Signature::of).collect();
    let v = walk_in(
        f,
        stage,
        callees,
        (globals, &[]),
        (!sigs.is_empty()).then_some(&sigs),
    );
    v.out.into_iter().map(|(r, _)| r).collect()
}

/// `all` on a program's instances, which also checks that each argument a call gives has the
/// type of the param it fills (a lend aside), so an instance picked for the wrong marks
/// (`Add<S>` given a `Rev<lent List>`) fails here rather than in a backend.
pub fn instances(fs: &[Func<CTy>], stage: Stage, globals: &[CTy]) -> Vec<Msg> {
    let callees = callees(fs);
    let sigs: Vec<_> = fs.iter().map(Signature::of).collect();
    (fs.iter())
        .flat_map(|f| instance(f, stage, &callees, globals, &sigs))
        .map(|e| Msg::internal(format!("{stage:?} IR: {e}")))
        .collect()
}

/// What instance `f` of a program breaks of `stage`'s contract, as [`instances`] checks each:
/// `insts` the instances its calls name, whose params check its arguments' types. One fn at a
/// time, so a pass runner verifies each instance after each pass.
pub fn instance(
    f: &Func<CTy>,
    stage: Stage,
    callees: &[Callee],
    globals: &[CTy],
    insts: &[Signature<CTy>],
) -> Vec<String> {
    let v = walk_in(f, stage, callees, (globals.len(), globals), Some(insts));
    v.out.into_iter().map(|(_, e)| e).collect()
}

/// The instances holding an error type, by name. The checker should have refused or resolved
/// each; until it does, the programs test keeps them in a list that only shrinks
/// (an `error-typed` row of `tests/status.tsv`), rather than the verifier refusing a program that runs.
pub fn error_typed(fs: &[Func<CTy>], callees: &[Callee], globals: usize) -> Vec<String> {
    (fs.iter())
        .filter_map(|f| {
            let of = walk(f, Stage::Raw, callees, globals).error_typed?;
            Some(format!("{}: {of}", f.shown))
        })
        .collect()
}

/// `check` on each fn, as internal messages.
pub fn all<'a, T: StageTy + PartialEq + std::fmt::Debug + 'a>(
    fs: impl IntoIterator<Item = &'a Func<T>>,
    stage: Stage,
    callees: &[Callee],
    globals: usize,
) -> Vec<Msg> {
    (fs.into_iter())
        .flat_map(|f| check(f, stage, callees, globals))
        .map(|e| Msg::internal(format!("{stage:?} IR: {e}")))
        .collect()
}

/// What lowering left unworked in the structs' field types, as `all` says it of a generic fn's
/// types: one message per fault.
pub fn fields<'a>(structs: impl IntoIterator<Item = &'a Vec<Ty>>) -> Vec<Msg> {
    let faults: std::collections::BTreeSet<_> = (structs.into_iter())
        .flatten()
        .filter_map(|t| t.wrong(Stage::Generic))
        .collect();
    (faults.into_iter())
        .map(|e| Msg::internal(format!("Generic IR: a field's type: {e}")))
        .collect()
}

/// What instance `func` breaks of the optimized contract against its canonical IR: each check
/// the optional passes left out is named by a `Proved` (contract 6, proof-accounted).
pub fn accounted(
    func: usize,
    canon: &Func<CTy>,
    opt: &Func<CTy>,
    proved: &[Proved],
) -> Vec<String> {
    let mut left = walk(opt, Stage::Optimized, &[], usize::MAX).checks;
    let mut out = Vec::new();
    for c in walk(canon, Stage::Canonical, &[], usize::MAX).checks {
        match left.iter().position(|x| *x == c) {
            Some(i) => {
                left.swap_remove(i);
            }
            None if (proved.iter()).any(|p| (p.func, p.kind, p.site) == (func, c.0, c.1)) => {}
            None => out.push(format!(
                "{}: its {:?} check at site {} left out with no fact proving it [{}]",
                opt.shown,
                c.0,
                c.1,
                Rule::UnprovedCheck.id()
            )),
        }
    }
    out
}

fn walk<'a, T: StageTy + PartialEq + std::fmt::Debug>(
    f: &'a Func<T>,
    stage: Stage,
    callees: &'a [Callee],
    globals: usize,
) -> V<'a, T> {
    walk_in(f, stage, callees, (globals, &[]), None)
}

/// `walk`, with the instances `insts` its calls name when their params are to be checked, and
/// the program's count of globals with the types of those known.
fn walk_in<'a, T: StageTy + PartialEq + std::fmt::Debug>(
    f: &'a Func<T>,
    stage: Stage,
    callees: &'a [Callee],
    (globals, global_tys): (usize, &'a [T]),
    insts: Option<&'a [Signature<T>]>,
) -> V<'a, T> {
    let mut v = V {
        f,
        stage,
        callees,
        globals,
        global_tys,
        insts,
        set: vec![false; f.locals.len()],
        loops: 0,
        out: Vec::new(),
        checks: Vec::new(),
        error_typed: None,
    };
    v.head();
    v.block(&f.body);
    if stage >= Stage::Raw {
        for l in released::faults(f) {
            let what = format!("local {l} read after a move or drop released it");
            v.bad(Rule::ReadAfterRelease, what);
        }
    }
    v
}

struct V<'a, T: IrStage> {
    f: &'a Func<T>,
    stage: Stage,
    callees: &'a [Callee],
    globals: usize,
    global_tys: &'a [T],
    insts: Option<&'a [Signature<T>]>,
    set: Vec<bool>,
    loops: usize,
    out: Vec<(Rule, String)>,
    checks: Vec<(CheckKind, Site)>,
    error_typed: Option<String>,
}

impl<T: StageTy + PartialEq + std::fmt::Debug> V<'_, T> {
    fn bad(&mut self, rule: Rule, what: String) {
        self.out
            .push((rule, format!("{}: {what} [{}]", self.f.shown, rule.id())));
    }

    fn ty(&mut self, t: &T) {
        self.ty_of(t, "an expression");
    }

    fn ty_of(&mut self, t: &T, of: &str) {
        if let Some(w) = t.wrong(self.stage) {
            self.bad(Rule::TypeForbidden, format!("{w}, as {of}'s type"));
        }
        if t.error() && self.error_typed.is_none() {
            self.error_typed = Some(format!("{of} {}", t.shown()));
        }
    }

    fn local(&mut self, l: usize) -> bool {
        let ok = l < self.f.locals.len();
        if !ok {
            self.bad(
                Rule::LocalUnknown,
                format!("local {l} of {}", self.f.locals.len()),
            );
        }
        ok
    }

    fn site(&mut self, s: Site) {
        if s as usize >= self.f.sites.len() {
            self.bad(
                Rule::SiteUnknown,
                format!("site {s} of {}", self.f.sites.len()),
            );
        }
    }

    fn head(&mut self) {
        let f = self.f;
        for &(p, _) in &f.params {
            if self.local(p) {
                self.set[p] = true;
            }
        }
        if f.n_captures > f.params.len() {
            self.bad(
                Rule::CapturesOverParams,
                format!("{} captures of {} params", f.n_captures, f.params.len()),
            );
        }
        for &l in &f.drops {
            self.local(l);
            let param = f.params.iter().position(|&(p, _)| p == l);
            if param.is_some_and(|k| f.params[k].1.lent() || f.views.get(k) == Some(&true)) {
                self.bad(
                    Rule::ReleasesLentParam,
                    format!("local {l}, a lent or viewed param, released by its frame"),
                );
            }
        }
        if self.stage < Stage::Raw && (!f.drops.is_empty() || f.views.contains(&true)) {
            self.bad(
                Rule::EarlyOwnership,
                "a drop or view chosen before ownership".into(),
            );
        }
        for (i, t) in f.locals.iter().enumerate() {
            self.ty_of(t, &format!("local {i}"));
        }
        self.ty_of(&f.ret, "the result");
        if let Some((_, t)) = &f.region {
            self.ty_of(t, "the region");
        }
    }

    fn block(&mut self, b: &[Stmt<T>]) {
        b.iter().for_each(|s| self.stmt(s));
    }

    /// A returned value: of the result type, once instances are there to say it.
    fn ret(&mut self, e: &Expr<T>) {
        self.expr(e, "a return");
        if self.insts.is_some() && e.ty != self.f.ret {
            let what = format!("a return of {:?}, not the result", e.ty);
            self.bad(Rule::ReturnType, what);
        }
    }

    fn stmt(&mut self, s: &Stmt<T>) {
        match s {
            Stmt::Let(l, e) => {
                self.expr(e, "");
                if self.local(*l) {
                    self.set[*l] = true;
                }
            }
            Stmt::Assign(p, e) => {
                self.expr(e, "");
                match p {
                    Place::Local(l) if self.local(*l) => self.set[*l] = true,
                    Place::Local(_) => {}
                    p => self.read(p),
                }
            }
            Stmt::Expr(e) => self.expr(e, ""),
            Stmt::Yield(e) | Stmt::Fact(e) => self.expr(e, "a yield or fact"),
            Stmt::Return(e) => e.iter().for_each(|e| self.ret(e)),
            Stmt::If(c, a, b) => {
                self.expr(c, "an if's condition");
                self.block(a);
                self.block(b);
            }
            Stmt::Loop(a, b, s) => {
                self.site(*s);
                self.loops += 1;
                self.block(a);
                self.block(b);
                self.loops -= 1;
            }
            Stmt::Walk { of, body, .. } => {
                self.ty(of);
                self.block(body);
            }
            Stmt::Switch(c, arms) => {
                self.expr(c, "a switch's value");
                arms.iter().for_each(|a| self.block(a));
                // A switch of no arm is a call of an empty set: nothing after it runs.
                if arms.is_empty() {
                    self.set.iter_mut().for_each(|s| *s = true);
                }
            }
            Stmt::Break | Stmt::Continue if self.loops == 0 => self.bad(
                Rule::StrayBreak,
                "a break or continue outside a loop".into(),
            ),
            Stmt::Break | Stmt::Continue => {}
            Stmt::Check {
                kind, cond, site, ..
            } => {
                self.site(*site);
                self.checks.push((*kind, *site));
                self.expr(cond, "a check");
                // A check that always fails, as an untyped part's trap: nothing after it runs.
                if matches!(cond.kind, EK::Bool(false)) {
                    self.set.iter_mut().for_each(|s| *s = true);
                }
            }
            Stmt::Region {
                target,
                args,
                var,
                body,
                site,
                body_site,
                ..
            } => {
                self.site(*site);
                self.site(*body_site);
                self.target(target);
                self.viewed(target, args);
                self.args(args, "a region's argument");
                if self.local(*var) {
                    self.set[*var] = true;
                }
                self.loops += 1;
                self.block(body);
                self.loops -= 1;
            }
            Stmt::LendOut(p) => self.read(p),
            Stmt::Drop(p) => {
                if self.stage < Stage::Raw {
                    self.bad(
                        Rule::EarlyOwnership,
                        "a drop before ownership placed it".into(),
                    );
                }
                match p {
                    Place::Local(l) => drop(self.local(*l)),
                    p => self.read(p),
                }
            }
            Stmt::Event(crate::ir::EventPoint { vals: es, .. }) => {
                // Each value is a call run as a statement of its own, its writes kept.
                es.iter().for_each(|e| self.expr(e, ""))
            }
        }
    }

    /// `inside`: what holds `e`, empty where it is the whole of a statement's value, the one
    /// place a call may be until the optional passes; an operator's call may be anywhere.
    fn expr(&mut self, e: &Expr<T>, inside: &str) {
        self.site(e.site);
        self.ty(&e.ty);
        let pure = self.stage < Stage::Optimized;
        match &e.kind {
            EK::Copy(p) | EK::Move(p) | EK::AddrOf(p) | EK::Tag(p) => self.read(p),
            EK::Lent(p) => {
                if self.stage == Stage::Generic {
                    self.bad(
                        Rule::EarlyOwnership,
                        "a lend before ownership chose it".into(),
                    );
                }
                self.read(p);
            }
            EK::Pass(p, _, s) => {
                if self.stage >= Stage::Raw {
                    self.bad(
                        Rule::UnsettledPass,
                        "a passed place ownership left unsettled".into(),
                    );
                }
                self.site(*s);
                self.read(p);
            }
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
                xs.iter().for_each(|x| self.expr(x, "a struct or closure"))
            }
            EK::WalkBuild { of, each, .. } => {
                self.ty(of);
                self.expr(each, "a walk's build");
            }
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.expr(x, "a conversion"),
            EK::Intr(op, xs, s) => {
                self.site(*s);
                self.args(xs, &format!("{op:?}'s argument"));
            }
            EK::Call(t, xs, s) => {
                let op =
                    matches!(t, Target::Inst(i) if self.callees.get(*i).is_some_and(|c| c.fast));
                if pure && !inside.is_empty() && !op {
                    self.bad(Rule::NestedCall, format!("a call inside {inside}"));
                }
                self.site(*s);
                self.target(t);
                self.viewed(t, xs);
                self.args(xs, "a call's argument");
                if let Target::Inst(i) = t {
                    self.params(*i, xs);
                    self.result(*i, &e.ty);
                }
            }
            EK::CallValue(g, xs, s) => {
                if self.stage >= Stage::Canonical {
                    self.bad(
                        Rule::ValueCall,
                        "a fn value called, not its set's instances".into(),
                    );
                }
                self.site(*s);
                self.expr(g, "a called value");
                self.args(xs, "a call's argument");
            }
            EK::DomLen(t) | EK::DomLo(t) | EK::DomHeld(t) | EK::DomCounted(t) => self.ty(t),
            EK::TypeValue(t) => {
                if self.stage >= Stage::Instances {
                    self.bad(
                        Rule::ValueParamRead,
                        "a value parameter's read left for an instance".into(),
                    );
                }
                self.ty(t);
            }
            EK::HasBound(t, _, ts) => [t].into_iter().chain(ts).for_each(|t| self.ty(t)),
            EK::Int(_) | EK::F64(_) | EK::Bool(_) | EK::Kept(..) | EK::Unit | EK::Text(_) => {}
        }
    }

    fn args(&mut self, xs: &[Arg<T>], inside: &str) {
        for a in xs {
            match a {
                Arg::Value(e) => self.expr(e, inside),
                Arg::View(p) | Arg::Lend(p) => self.read(p),
            }
        }
    }

    /// After ownership, a view is given only to a param its callee views; one the callee
    /// owns takes a copy.
    fn viewed(&mut self, t: &Target<T>, xs: &[Arg<T>]) {
        let Target::Inst(i) = t else { return };
        let Some(c) = self.callees.get(*i).filter(|_| self.stage >= Stage::Raw) else {
            return;
        };
        for (j, x) in xs.iter().enumerate() {
            if matches!(x, Arg::View(_)) && c.views.get(j) != Some(&true) {
                self.bad(
                    Rule::ViewToOwner,
                    format!("a view given to param {j} of {}, which owns it", c.shown),
                );
            }
        }
    }

    /// Each argument of a call of instance `i` that is a value, a viewed local or a viewed
    /// global has the type of the param it fills.
    fn params(&mut self, i: usize, xs: &[Arg<T>]) {
        let Some(g) = self.insts.and_then(|s| s.get(i)) else {
            return;
        };
        for (k, (a, p)) in xs.iter().zip(&g.params).enumerate() {
            let given = match a {
                Arg::Value(e) => &e.ty,
                Arg::View(Place::Local(l)) if *l < self.f.locals.len() => &self.f.locals[*l],
                Arg::View(Place::Global(g)) if *g < self.global_tys.len() => &self.global_tys[*g],
                _ => continue,
            };
            if let Some(want) = p.as_ref().filter(|t| *t != given) {
                self.bad(
                    Rule::ArgumentType,
                    format!("{}'s param {k}, a {want:?}, given a {given:?}", g.shown),
                );
            }
        }
    }

    /// A call of instance `i` has the type its result is made with, lent marks included: a
    /// caller that took a lent view for its own storage would release what it never held.
    fn result(&mut self, i: usize, got: &T) {
        if let Some(g) = self.insts.and_then(|s| s.get(i)).filter(|g| g.ret != *got) {
            self.bad(
                Rule::ResultType,
                format!("a call of {} typed {got:?}, not its result", g.shown),
            );
        }
    }

    fn target(&mut self, t: &Target<T>) {
        let linked = self.stage >= Stage::Instances;
        match t {
            Target::Fn(_) | Target::Case | Target::Trait { .. } if linked => {
                self.bad(Rule::UnlinkedCall, "a call that names no instance".into())
            }
            Target::Inst(_) if !linked => {
                self.bad(Rule::EarlyInstance, "an instance called before link".into())
            }
            Target::Inst(i) if *i >= self.callees.len() => self.bad(
                Rule::InstanceUnknown,
                format!("instance {i} of {}", self.callees.len()),
            ),
            Target::Value(e) => {
                if self.stage >= Stage::Canonical {
                    self.bad(
                        Rule::ValueCall,
                        "a fn value called, not its set's instances".into(),
                    );
                }
                self.expr(e, "a called value");
            }
            Target::Trait {
                args,
                self_ty,
                targs,
                ret,
                ..
            } => (args.iter().chain(targs).chain([self_ty, ret])).for_each(|t| self.ty(t)),
            _ => {}
        }
    }

    fn read(&mut self, p: &Place<T>) {
        match p {
            Place::Local(l) => {
                if self.local(*l) && !self.set[*l] {
                    self.bad(
                        Rule::ReadBeforeSet,
                        format!("local {l} read before it is set"),
                    );
                }
            }
            Place::Global(g) => {
                if *g >= self.globals {
                    self.bad(
                        Rule::GlobalUnknown,
                        format!("global {g} of {}", self.globals),
                    );
                }
            }
            Place::Named(c) => {
                if !matches!(self.stage, Stage::Generic) {
                    self.bad(
                        Rule::UnnumberedConst,
                        format!("const {c:?} that link gave no global"),
                    );
                }
            }
            Place::Slot(b, i) => {
                self.read(b);
                self.read(&Place::Local(*i));
            }
            Place::Field(b, _)
            | Place::Variant(b, _)
            | Place::Deref(b)
            | Place::Through(b)
            | Place::Walked(_, b, _) => self.read(b),
        }
    }
}

mod released;
#[cfg(test)]
mod tests;
