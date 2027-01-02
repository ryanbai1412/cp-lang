//! Canonical IR to optimized IR (contract 06), which the fast engine and the C++ run: the
//! checks the facts prove left out (`facts`), each plain or owned global private to an entry made
//! one of its locals, each stable borrow read in place (`borrow`), each copy of a variable
//! at its last read a move (`last`), each flag a branch sets only for the next branch to test folded into the
//! first, then each plain temporary that only carries a value to the next statement forwarded
//! into it. The reference interpreter runs canonical
//! IR, so the suite compares the two on every case.
mod borrow;
pub mod facts;
mod last;
mod submission;
pub use submission::{shared_literals, submission, write_only};

use cpl_base::ev;
use cpl_base::log::{Level, Log, Topic};
use cpl_ir::ir::*;
use cpl_ir::prog::{CTy, Program};
use cpl_ir::verify::{Callee, Signature};
use cpl_ty::ty::Holds;
use std::collections::BTreeSet;

/// What every instance's optimization reads of the whole program (`incremental.md`,
/// `optimized(instance)`): the globals the proofs read, and those shared
/// across the main and per-case frames or named by any other function.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Shared {
    pub facts: facts::Globals,
    pub named: BTreeSet<usize>,
}
impl Shared {
    fn program(funcs: &[Func<CTy>], main: usize) -> Self {
        let mut shared = Self::default();
        let mut entries = BTreeSet::new();
        let multitest = funcs.iter().any(|f| f.key == FuncKey::Case);
        for (i, f) in funcs.iter().enumerate() {
            shared.facts.add(&facts::Globals::of(i, f, main));
            if i == main && !multitest {
                continue;
            }
            let names = named_globals(f);
            if i == main || f.key == FuncKey::Case {
                shared.named.extend(entries.intersection(&names));
                entries.extend(names);
            } else {
                shared.named.extend(names);
            }
        }
        shared
    }
}

/// Global slots a body mentions, in its own numbering.
pub fn named_globals(f: &Func<CTy>) -> BTreeSet<usize> {
    let mut names = BTreeSet::new();
    read_places(&f.body, &mut |p| {
        if let Place::Global(g) = p.root() {
            names.insert(*g);
        }
    });
    names
}

/// Each instance's passes, in order. The whole-program C++ pass runs separately.
pub const PASSES: [&str; 6] = ["facts", "localize", "borrow", "last", "fold", "forward"];

/// Instance and pass of a program's transform `k`.
pub fn transform(k: usize) -> (usize, &'static str) {
    (k / PASSES.len(), PASSES[k % PASSES.len()])
}

/// What optimizing one instance reads, by name: the program's `Shared` part, the globals'
/// types, the entry, what a type holds, and the program's canonical instances (`insts`,
/// with the `callees` their calls name), which the verifier checks each pass's output against.
pub struct Inputs<'a> {
    pub shared: &'a Shared,
    pub globals: &'a [CTy],
    pub main: usize,
    pub holds: &'a dyn Fn(&CTy) -> Holds,
    pub callees: &'a [Callee],
    pub insts: &'a [Signature<CTy>],
}

/// One instance optimized: its IR, the checks its passes proved, and what the verifier found
/// after the first pass whose output broke the optimized contract (`after opt.PASS: FAULT`),
/// when one did. The passes after a broken one do not run.
#[derive(PartialEq)]
pub struct Optimized {
    pub func: Func<CTy>,
    pub proved: Vec<Proved>,
    pub faults: Vec<String>,
    events: Vec<PassEvent>,
}

impl Optimized {
    /// Replay in program order, with this build's instance label even on a cache hit.
    pub fn report(&self, log: Log) {
        for event in &self.events {
            event.emit(log);
        }
    }
}

#[derive(PartialEq)]
enum PassEvent {
    Facts(usize),
    Changed(&'static str, bool),
    Rewrites(&'static str, usize, bool),
}

impl PassEvent {
    fn emit(&self, log: Log) {
        match *self {
            Self::Facts(n) => ev!(log, Opt, Debug, "pass", pass = "facts", proved = n),
            Self::Changed(name, changed) => {
                ev!(log, Opt, Debug, "pass", pass = name, changed = changed)
            }
            Self::Rewrites(name, count, program) => ev!(
                log,
                Opt,
                Debug,
                "rewrites",
                pass = name,
                count = count,
                program = program
            ),
        }
    }
}

/// Submission passes run at assembly and can report immediately.
enum PassLog<'a> {
    Live(Log<'a>),
    Record(&'a mut Vec<PassEvent>),
}

impl PassLog<'_> {
    fn enabled(&self) -> bool {
        match self {
            Self::Live(log) => log.on(Topic::Opt, Level::Debug),
            Self::Record(_) => true,
        }
    }

    fn push(&mut self, event: PassEvent) {
        match self {
            Self::Live(log) => event.emit(*log),
            Self::Record(events) => events.push(event),
        }
    }
}

/// Instance `i`'s optimized IR from its canonical IR `f`, each pass's output verified
/// ([`Runner::verify`]). With `opt=debug`, each pass says whether it changed the fn
/// (`opt.pass`); `cpl-dev dump --diff` shows how. `keep` gets the fn after each pass, every pass
/// named for every fn; a pass `runs` refuses (by its index in [`PASSES`]) leaves the fn as it is.
pub fn optimize_one(
    i: usize,
    f: &Func<CTy>,
    v: &Inputs,
    debug: bool,
    runs: &dyn Fn(usize) -> bool,
    keep: &mut dyn FnMut(&'static str, &Func<CTy>),
) -> Optimized {
    let canon = f;
    let (mut f, proved) = match runs(0) {
        true => facts::prove(i, canon, &v.shared.facts),
        false => (canon.clone(), Vec::new()),
    };
    let mut events = Vec::new();
    let log = if debug {
        events.push(PassEvent::Facts(proved.len()));
        PassLog::Record(&mut events)
    } else {
        PassLog::Live(Log::OFF)
    };
    let mut r = Runner {
        i,
        canon,
        v,
        log,
        keep,
        proved,
        faults: Vec::new(),
    };
    (r.keep)("facts", &f);
    if runs(0) {
        r.verify("facts", &f);
    }
    let entry = i == v.main || f.key == FuncKey::Case;
    r.pass(entry && runs(1), "localize", &mut f, |f, _| localize(f, v));
    let plain = |t: &CTy| (v.holds)(t) == Holds::Nothing;
    r.recovery(runs(2), "borrow", &mut f, |f| borrow::borrow(f, &plain));
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    // Replacing a copy with a move preserves the number of mentions.
    r.recovery(runs(3), "last", &mut f, |f| last::last(f, v.callees, &uses));
    let flags: Vec<bool> = (f.locals.iter().zip(&uses))
        .map(|(t, &n)| *t == CTy::Bool && n == 3)
        .collect();
    r.pass(runs(4), "fold", &mut f, |f, _| fold(&mut f.body, &flags));
    let plain: Vec<bool> = f.locals.iter().map(plain).collect();
    r.pass(runs(5), "forward", &mut f, |f, _| {
        forward(&mut f.body, &uses, &plain)
    });
    Optimized {
        func: f,
        proved: r.proved,
        faults: r.faults,
        events,
    }
}

/// Count all mentions, including bindings. A parameter is never a temporary.
fn local_uses(n: usize, params: &[(usize, Mode)], body: &mut [Stmt<CTy>]) -> Vec<usize> {
    let mut uses = vec![0usize; n];
    for (l, _) in params {
        uses[*l] = usize::MAX;
    }
    visit_places(body, &mut |p| {
        if let Place::Local(l) = p.root_mut() {
            uses[*l] = uses[*l].saturating_add(1);
        }
    });
    uses
}

/// The pass runner of one instance: runs each pass, hands `keep` its output and verifies it.
struct Runner<'r, 'a, K> {
    i: usize,
    canon: &'r Func<CTy>,
    v: &'r Inputs<'a>,
    log: PassLog<'r>,
    keep: K,
    proved: Vec<Proved>,
    faults: Vec<String>,
}

/// A pass's output, or what the verifier found after a pass: each fault names the pass and
/// the function. The optimizer is at fault, and nothing is printed from its output.
fn verified<T>(out: T, faults: Vec<String>) -> Result<T, Vec<String>> {
    match faults.is_empty() {
        true => Ok(out),
        false => Err(faults),
    }
}

/// A runner of instance `i` that keeps no pass's output.
fn runner<'r, 'a>(
    i: usize,
    fs: &'r [Func<CTy>],
    v: &'r Inputs<'a>,
    log: Log<'r>,
    proved: Vec<Proved>,
) -> Runner<'r, 'a, impl FnMut(&'static str, &Func<CTy>)> {
    Runner {
        i,
        canon: &fs[i],
        v,
        log: PassLog::Live(log.at(&fs[i].shown)),
        keep: |_: &'static str, _: &Func<CTy>| {},
        proved,
        faults: Vec::new(),
    }
}

impl<K: FnMut(&'static str, &Func<CTy>)> Runner<'_, '_, K> {
    /// Count successful rewrites, including multiple sites in the same
    /// function. A skipped pass produces no event.
    fn recovery(
        &mut self,
        on: bool,
        name: &'static str,
        f: &mut Func<CTy>,
        run: impl FnOnce(&mut Func<CTy>) -> usize,
    ) {
        self.pass(on, name, f, |f, runner| {
            let count = run(f);
            let program = f.written || matches!(f.key, FuncKey::Main | FuncKey::Case);
            runner.log.push(PassEvent::Rewrites(name, count, program));
        });
    }

    /// Runs `run` on `f` when `on` and no pass before it broke the contract, then hands `keep`
    /// the result and verifies it; when the log wants it, says whether `run` changed `f`.
    fn pass(
        &mut self,
        on: bool,
        name: &'static str,
        f: &mut Func<CTy>,
        run: impl FnOnce(&mut Func<CTy>, &mut Self),
    ) {
        let on = on && self.faults.is_empty();
        if on {
            let before = self.log.enabled().then(|| f.body.clone());
            run(f, self);
            if let Some(before) = before {
                self.log.push(PassEvent::Changed(name, f.body != before));
            }
        }
        (self.keep)(name, f);
        if on {
            self.verify(name, f);
        }
    }

    /// The verifier on pass `name`'s output `f`: optimized IR's contract, and every check the
    /// canonical fn makes that `f` leaves out named by a proof.
    fn verify(&mut self, name: &'static str, f: &Func<CTy>) {
        use cpl_ir::verify::{accounted, instance, Stage};
        let v = self.v;
        let mut out = instance(f, Stage::Optimized, v.callees, v.globals, v.insts);
        out.extend(accounted(self.i, self.canon, f, &self.proved));
        self.faults = (out.into_iter())
            .map(|e| format!("after opt.{name}: {e}"))
            .collect();
    }
}

/// What [`optimize_one`] reads of `p` and its canonical `funcs`, handed to `k`.
pub fn with_inputs<R>(funcs: &[Func<CTy>], p: &Program, k: impl FnOnce(&Inputs) -> R) -> R {
    let shared = Shared::program(funcs, p.main);
    let callees = cpl_ir::verify::callees(funcs);
    k(&Inputs {
        shared: &shared,
        globals: &p.globals,
        main: p.main,
        holds: &|t| p.holds(t),
        callees: &callees,
        insts: &funcs.iter().map(Signature::of).collect::<Vec<_>>(),
    })
}

/// Each instance of `p` after each pass, in pass order (`cpl-dev dump --after-all`); the last
/// is what [`optimize`] gives.
pub fn optimize_passes(funcs: &[Func<CTy>], p: &Program) -> Vec<Vec<(&'static str, Func<CTy>)>> {
    with_inputs(funcs, p, |v| {
        (funcs.iter().enumerate())
            .map(|(i, f)| {
                let mut after = Vec::new();
                let all = |_| true;
                optimize_one(i, f, v, false, &all, &mut |n, g| after.push((n, g.clone())));
                after
            })
            .collect()
    })
}

/// Every instance of `p` optimized, each from its own canonical IR and the join of their
/// `Shared` parts; `label` names instance `i` in the log. With `limit`, only the program's first
/// `limit` transforms run ([`transform`]), so a bisect over it names the pass that breaks a run.
/// The faults are what the verifier found after each instance's passes, labelled.
pub fn optimize(
    funcs: &[Func<CTy>],
    p: &Program,
    log: Log,
    label: &dyn Fn(usize) -> String,
    limit: Option<usize>,
) -> (Vec<Func<CTy>>, Vec<Proved>, Vec<String>) {
    with_inputs(funcs, p, |v| {
        let mut proved = Vec::new();
        let mut faults = Vec::new();
        let out = (funcs.iter().enumerate())
            .map(|(i, f)| {
                let name = log.wants(Topic::Opt, Level::Debug).then(|| label(i));
                let at = name.as_deref().map_or(log, |n| log.at(n));
                let runs = |j: usize| limit.is_none_or(|n| i * PASSES.len() + j < n);
                let mut o = optimize_one(
                    i,
                    f,
                    v,
                    at.on(Topic::Opt, Level::Debug),
                    &runs,
                    &mut |_, _| {},
                );
                o.report(at);
                proved.append(&mut o.proved);
                faults.extend(o.faults.into_iter().map(|e| format!("{}: {e}", label(i))));
                o.func
            })
            .collect();
        (out, proved, faults)
    })
}

/// Main runs once. A case starts with fresh state on every call (R10.1.1).
/// A name shared across the divider must keep its program lifetime.
/// Keep shared and lent slots in place. For owned storage, the existing
/// overwrite drops follow the slot and the frame takes over its final drop.
fn localize(m: &mut Func<CTy>, v: &Inputs<'_>) {
    let mut slots = vec![None; v.globals.len()];
    visit_places(&mut m.body, &mut |p| {
        let root = p.root_mut();
        let Place::Global(g) = *root else { return };
        *root = slots[g]
            .get_or_insert_with(|| {
                let ty = &v.globals[g];
                let holds = (v.holds)(ty);
                if v.shared.named.contains(&g) || holds == Holds::Address {
                    return Place::Global(g);
                }
                let l = m.locals.len();
                m.locals.push(ty.clone());
                if holds == Holds::Storage {
                    m.drops.push(l);
                }
                Place::Local(l)
            })
            .clone();
    });
}

fn scalar(t: &CTy) -> bool {
    matches!(
        t,
        CTy::Int | CTy::Bool | CTy::Char | CTy::U64 | CTy::I128 | CTy::F64 | CTy::Dom(_)
    )
}

/// The flag set to a literal at the end of a branch.
fn flag_set(b: &[Stmt<CTy>]) -> Option<(usize, bool)> {
    let Stmt::Assign(Place::Local(f), e) = b.last()? else {
        return None;
    };
    let EK::Bool(v) = e.kind else { return None };
    Some((*f, v))
}

/// `if c: A; f = a else: B; f = !a` then `if f: X else: Y` becomes `if c: A; X else: B; Y`
/// (or `Y`, `X` when `a` is false): `f` is a `Bool` named only by the two sets and the test.
fn fold(b: &mut Vec<Stmt<CTy>>, flags: &[bool]) {
    let mut i = 0;
    while i < b.len() {
        let (head, tail) = b.split_at_mut(i + 1);
        if let (Stmt::If(_, x, y), Some(Stmt::If(t, xx, yy))) = (&mut head[i], tail.first_mut()) {
            if let (Some((f, a)), Some((g, z)), EK::Copy(Place::Local(h))) =
                (flag_set(x), flag_set(y), &t.kind)
            {
                if f == g && f == *h && flags[f] && a != z {
                    let (xx, yy) = (std::mem::take(xx), std::mem::take(yy));
                    let (to_x, to_y) = if a { (xx, yy) } else { (yy, xx) };
                    x.pop();
                    y.pop();
                    x.extend(to_x);
                    y.extend(to_y);
                    b.remove(i + 1);
                    continue;
                }
            }
        }
        match &mut b[i] {
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                fold(x, flags);
                fold(y, flags);
            }
            Stmt::Switch(_, arms) => arms.iter_mut().for_each(|a| fold(a, flags)),
            Stmt::Region { body, .. } => fold(body, flags),
            _ => {}
        }
        i += 1;
    }
}

/// `Let(t, e)` and a next statement that only reads `t` once become that statement on `e`,
/// evaluated where `t` was: `t` is plain (it holds neither storage nor an address, so no count
/// or lend is lost) and named nowhere else, and the place assigned is
/// reached by fields alone, so finding it reads nothing `e` could change.
fn forward(b: &mut Vec<Stmt<CTy>>, uses: &[usize], plain: &[bool]) {
    borrow::rewrite_blocks(b, &mut |block| {
        // Leave a forwarded value in the next statement so a chain folds in
        // one scan. Compact survivors in place instead of shifting the tail.
        let mut kept = 0;
        for i in 0..block.len() {
            if forward_pair(&mut block[i..], uses, plain) {
                continue;
            }
            if kept != i {
                block.swap(kept, i);
            }
            kept += 1;
        }
        block.truncate(kept);
    });
}

fn forward_pair(tail: &mut [Stmt<CTy>], uses: &[usize], plain: &[bool]) -> bool {
    let [Stmt::Let(t, value), next, ..] = tail else {
        return false;
    };
    let read = match next {
        Stmt::Let(_, e) | Stmt::Return(Some(e)) => e,
        Stmt::Assign(p, e) if by_fields(p) => e,
        _ => return false,
    };
    // A domain temporary may hold an Int with a different type.
    if uses[*t] != 2 || !plain[*t] || value.ty != read.ty || read.kind != EK::Copy(Place::Local(*t))
    {
        return false;
    }
    std::mem::swap(value, read);
    true
}

/// Whether `p` is a local or global or a field of one, through lent slots at most.
fn by_fields(p: &Place) -> bool {
    match p {
        Place::Walked(gen, ..) => match *gen {},
        Place::Local(_) | Place::Global(_) | Place::Named(_) => true,
        Place::Field(b, _) | Place::Through(b) => by_fields(b),
        Place::Variant(..) | Place::Deref(_) | Place::Slot(..) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn e(kind: EK<CTy>) -> Expr<CTy> {
        Expr {
            kind,
            ty: CTy::Bool,
            site: 0,
        }
    }
    fn set(f: usize, v: bool) -> Stmt<CTy> {
        Stmt::Assign(Place::Local(f), e(EK::Bool(v)))
    }

    pub(super) fn func(body: Vec<Stmt<CTy>>) -> Func<CTy> {
        Func {
            cpp: None,
            key: FuncKey::Main,
            name: String::new(),
            params: vec![],
            n_captures: 0,
            maker: None,
            locals: vec![CTy::Int],
            names: vec![],
            vars: vec![],
            temps: vec![],
            views: vec![],
            lent: Vec::new(),
            drops: vec![],
            body,
            ret: CTy::Int,
            region: None,
            written: false,
            sites: vec![
                cpl_base::ids::ItemId::file(cpl_base::ids::FileId::new("m"), "m".into())
                    .at(cpl_base::ids::Span::new(0, 0)),
            ],
            origins: vec![0],
            shown: String::new(),
            fast: None,
            guards: vec![],
            owned_result: false,
            moving: false,
            declared: vec![],
        }
    }

    #[test]
    fn a_global_another_fn_names_stays_a_global_and_one_it_does_not_becomes_a_local() {
        let int = |p: Place| Expr {
            kind: EK::Copy(p),
            ty: CTy::Int,
            site: 0,
        };
        let one = Expr {
            kind: EK::Int(1),
            ty: CTy::Int,
            site: 0,
        };
        let main = func(vec![
            Stmt::Assign(Place::Local(0), one.clone()),
            Stmt::Assign(Place::Global(0), int(Place::Local(0))),
        ]);
        for names in [false, true] {
            let other = func(match names {
                true => vec![Stmt::Expr(int(Place::Global(0)))],
                false => vec![
                    Stmt::Assign(Place::Local(0), one.clone()),
                    Stmt::Expr(int(Place::Local(0))),
                ],
            });
            let shared = Shared::program(&[main.clone(), other], 0);
            let v = Inputs {
                shared: &shared,
                globals: &[CTy::Int],
                main: 0,
                holds: &|_| Holds::Nothing,
                callees: &[],
                insts: &[],
            };
            let m = optimize_one(0, &main, &v, false, &|_| true, &mut |_, _| {});
            assert!(m.faults.is_empty(), "{:?}", m.faults);
            assert_eq!(m.func.locals.len() == 1, names, "{:?}", m.func);
        }
    }

    #[test]
    fn a_pass_the_limit_refuses_leaves_the_fn_as_it_was() {
        let int = |p: Place| Expr {
            kind: EK::Copy(p),
            ty: CTy::Int,
            site: 0,
        };
        let main = func(vec![Stmt::Assign(Place::Global(0), int(Place::Local(0)))]);
        let shared = Shared::program(std::slice::from_ref(&main), 0);
        let v = Inputs {
            shared: &shared,
            globals: &[CTy::Int],
            main: 0,
            holds: &|_| Holds::Nothing,
            callees: &[],
            insts: &[],
        };
        let localize = PASSES.iter().position(|p| *p == "localize").unwrap();
        let mut seen = Vec::new();
        let m = optimize_one(0, &main, &v, false, &|j| j != localize, &mut |n, _| {
            seen.push(n)
        });
        assert_eq!(m.func.locals, main.locals);
        assert_eq!(seen, PASSES);
        assert_eq!(transform(PASSES.len() + 1), (1, "localize"));
    }

    #[test]
    fn a_flag_set_for_the_next_branch_folds_into_the_first() {
        let mut b = vec![
            Stmt::If(
                e(EK::Copy(Place::Local(0))),
                vec![set(1, false)],
                vec![set(1, true)],
            ),
            Stmt::If(
                e(EK::Copy(Place::Local(1))),
                vec![Stmt::Break],
                vec![Stmt::Continue],
            ),
        ];
        fold(&mut b, &[false, true]);
        let [Stmt::If(_, x, y)] = &b[..] else {
            panic!("not folded: {b:?}")
        };
        assert!(matches!(&x[..], [Stmt::Continue]) && matches!(&y[..], [Stmt::Break]));
    }

    #[test]
    fn forwarding_compacts_chains_in_order_inside_branches() {
        let copy = |l| e(EK::Copy(Place::Local(l)));
        let mut b = vec![Stmt::If(
            e(EK::Bool(true)),
            vec![
                Stmt::Let(0, e(EK::Bool(true))),
                Stmt::Let(1, copy(0)),
                Stmt::Assign(Place::Local(2), copy(1)),
                Stmt::Let(3, e(EK::Bool(false))),
                Stmt::Return(Some(copy(3))),
            ],
            vec![],
        )];
        forward(&mut b, &[2; 4], &[true; 4]);
        let [Stmt::If(_, yes, _)] = &b[..] else {
            panic!()
        };
        assert!(matches!(&yes[..],
            [Stmt::Assign(Place::Local(2), a), Stmt::Return(Some(r))]
                if a.kind == EK::Bool(true) && r.kind == EK::Bool(false)
        ));
    }

    #[test]
    fn a_temporary_of_another_type_than_its_value_stays() {
        let int = Expr {
            ty: CTy::Int,
            ..e(EK::Int(1))
        };
        let mut b = vec![
            Stmt::Let(0, int),
            Stmt::Return(Some(e(EK::Copy(Place::Local(0))))),
        ];
        forward(&mut b, &[2], &[true]);
        assert_eq!(b.len(), 2);
        b[0] = Stmt::Let(0, e(EK::Bool(true)));
        forward(&mut b, &[2], &[true]);
        assert!(matches!(&b[..], [Stmt::Return(Some(x))] if x.kind == EK::Bool(true)));
    }

    #[test]
    fn a_flag_read_elsewhere_stays() {
        let mut b = vec![
            Stmt::If(
                e(EK::Copy(Place::Local(0))),
                vec![set(1, true)],
                vec![set(1, false)],
            ),
            Stmt::If(e(EK::Copy(Place::Local(1))), vec![Stmt::Break], vec![]),
        ];
        fold(&mut b, &[false, false]);
        assert_eq!(b.len(), 2);
    }

    #[test]
    fn a_pass_that_breaks_the_optimized_contract_is_named_and_the_passes_after_it_do_not_run() {
        let int = |p: Place| Expr {
            kind: EK::Copy(p),
            ty: CTy::Int,
            site: 0,
        };
        let main = func(vec![Stmt::Expr(int(Place::Local(0)))]);
        let shared = Shared::default();
        let v = Inputs {
            shared: &shared,
            globals: &[],
            main: 0,
            holds: &|_| Holds::Nothing,
            callees: &[],
            insts: &[],
        };
        let mut kept = Vec::new();
        let mut keep = |n: &'static str, _: &Func<CTy>| kept.push(n);
        let mut r = Runner {
            i: 0,
            canon: &main,
            v: &v,
            log: PassLog::Live(Log::OFF),
            keep: &mut keep,
            proved: Vec::new(),
            faults: Vec::new(),
        };
        let mut f = main.clone();
        r.pass(true, "fold", &mut f, |f, _| {
            f.body.push(Stmt::Expr(int(Place::Local(7))))
        });
        r.pass(true, "forward", &mut f, |_, _| {
            panic!("ran after a broken pass")
        });
        let faults = r.faults.clone();
        assert!(
            !faults.is_empty() && faults.iter().all(|e| e.starts_with("after opt.fold: ")),
            "{faults:?}"
        );
        assert_eq!(kept, ["fold", "forward"]);
    }
}
