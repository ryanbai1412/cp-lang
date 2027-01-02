//! A reachable read requires a local to have a value on every incoming path.
//! Track the reasons it can be missing in the same traversal, even when
//! different branches give different reasons. None means no path reaches here.
use crate::ir::{Arg, EventPoint, Exits, Expr, Func, IrStage, Place, Stmt, Target, EK};
use std::collections::{BTreeMap, BTreeSet};

const AVAILABLE: u8 = 0;
const UNSET: u8 = 1;
const RELEASED: u8 = 2;
const STALE: u8 = 4;
type State = Option<Locals>;

#[derive(Clone, Default, PartialEq)]
struct Locals {
    missing: Vec<u8>,
    // The possible sources of each lent binding, joined at the same points as availability.
    sources: BTreeMap<usize, BTreeSet<Source>>,
}

/// A local and a prefix of record fields. An index, dereference or variant
/// ends the precise part of the path, so changing any part then overlaps.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Source {
    root: usize,
    fields: Vec<usize>,
}

impl Source {
    fn of<T: IrStage>(p: &Place<T>) -> Option<Self> {
        let mut fields = Vec::new();
        let mut base = p;
        loop {
            match base {
                Place::Local(root) => {
                    fields.reverse();
                    return Some(Self {
                        root: *root,
                        fields,
                    });
                }
                Place::Global(_) | Place::Named(_) => return None,
                Place::Field(parent, i) => {
                    fields.push(*i);
                    base = parent;
                }
                Place::Variant(parent, _)
                | Place::Deref(parent)
                | Place::Slot(parent, _)
                | Place::Through(parent)
                | Place::Walked(_, parent, _) => {
                    fields.clear();
                    base = parent;
                }
            }
        }
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.root == other.root
            && (self.fields.starts_with(&other.fields) || other.fields.starts_with(&self.fields))
    }
}

impl Locals {
    fn invalidate<T: IrStage>(&mut self, p: &Place<T>) {
        if self.sources.is_empty() {
            return;
        }
        let Some(written) = Source::of(p) else { return };
        for (&local, sources) in &self.sources {
            if sources.iter().any(|source| source.overlaps(&written)) {
                self.missing[local] |= STALE;
            }
        }
    }

    fn bind<T: IrStage>(&mut self, l: usize, lent: &[bool], value: Option<&Expr<T>>) {
        if l >= self.missing.len() {
            return;
        }
        self.invalidate(&Place::<T>::Local(l));
        self.missing[l] = AVAILABLE;
        if lent.get(l) != Some(&true) {
            return;
        }
        // Only direct loans have a source visible here. A call result or a
        // region item starts a new binding with no known local source.
        let source = value.and_then(|e| {
            if let EK::Copy(p) | EK::Lent(p) = &e.kind {
                return Source::of(p);
            }
            None
        });
        let Some(source) = source else {
            self.sources.remove(&l);
            return;
        };
        // A reloan keeps the original storage even when the intermediate
        // binding changes. Keep its whole source conservatively, so a loop
        // forwarding a projection cannot grow paths without bound.
        if lent.get(source.root) == Some(&true) {
            if let Some(owners) = self.sources.get(&source.root) {
                self.sources.insert(l, owners.clone());
            } else {
                self.sources.remove(&l);
            }
        } else {
            self.sources.insert(l, BTreeSet::from([source]));
        }
    }
}

#[derive(Default)]
pub(super) struct Faults {
    pub unset: BTreeSet<usize>,
    pub released: BTreeSet<usize>,
    pub stale: BTreeSet<usize>,
}

pub(super) fn faults<T: IrStage>(f: &Func<T>) -> Faults {
    let mut initial = vec![UNSET; f.locals.len()];
    for &(l, _) in &f.params {
        mark(&mut initial, l, AVAILABLE);
    }
    let mut flow = Flow {
        lent: &f.lent,
        ..Flow::default()
    };
    flow.block(
        &f.body,
        Some(Locals {
            missing: initial,
            sources: BTreeMap::new(),
        }),
    );
    flow.out
}

#[derive(Default)]
struct Flow<'a> {
    lent: &'a [bool],
    out: Faults,
    exits: Vec<Exits<Locals>>,
}

enum Iteration {
    Loop,
    Fields,
    Yield(usize),
}

fn combine(mut left: Locals, right: Locals) -> Locals {
    for (local, sources) in right.sources {
        left.sources.entry(local).or_default().extend(sources);
    }
    for (slot, other) in left.missing.iter_mut().zip(right.missing) {
        *slot |= other;
    }
    left
}

fn join(a: State, b: State) -> State {
    match (a, b) {
        (None, s) | (s, None) => s,
        (Some(a), Some(b)) => Some(combine(a, b)),
    }
}

fn mark(s: &mut [u8], l: usize, value: u8) {
    if let Some(x) = s.get_mut(l) {
        *x = value;
    }
}

impl Flow<'_> {
    fn block<T: IrStage>(&mut self, b: &[Stmt<T>], s: State) -> State {
        b.iter().try_fold(s?, |s, st| self.stmt(st, s))
    }

    fn stmt<T: IrStage>(&mut self, st: &Stmt<T>, mut s: Locals) -> State {
        match st {
            Stmt::Let(l, e) => {
                self.expr(e, &mut s);
                s.bind(*l, self.lent, Some(e));
            }
            Stmt::Assign(p, e) => {
                self.expr(e, &mut s);
                match p {
                    Place::Local(l) => s.bind(*l, self.lent, Some(e)),
                    p => {
                        self.read(p, &s);
                        s.invalidate(p);
                    }
                }
            }
            Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) => self.expr(e, &mut s),
            Stmt::Event(EventPoint { vals, .. }) => vals.iter().for_each(|e| self.expr(e, &mut s)),
            Stmt::Drop(p @ Place::Local(l)) => {
                s.invalidate(p);
                mark(&mut s.missing, *l, RELEASED);
            }
            Stmt::LendOut(p) | Stmt::Drop(p) => {
                self.read(p, &s);
                s.invalidate(p);
            }
            Stmt::Return(e) => {
                e.iter().for_each(|e| self.expr(e, &mut s));
                return None;
            }
            Stmt::Break | Stmt::Continue => {
                if let Some(x) = self.exits.last_mut() {
                    x.record(matches!(st, Stmt::Break), s, combine);
                }
                return None;
            }
            Stmt::Check { cond, .. } => {
                self.expr(cond, &mut s);
                if matches!(cond.kind, EK::Bool(false)) {
                    return None;
                }
            }
            Stmt::If(c, a, b) => {
                self.expr(c, &mut s);
                // Linking selects bound tests and unrolls field walks into
                // literal branches. The other arm contains no code.
                if let EK::Bool(taken) = c.kind {
                    return self.block(if taken { a } else { b }, Some(s));
                }
                let then = self.block(a, Some(s.clone()));
                return join(then, self.block(b, Some(s)));
            }
            Stmt::Switch(c, arms) => {
                self.expr(c, &mut s);
                let mut out = None;
                for a in arms {
                    out = join(out, self.block(a, Some(s.clone())));
                }
                return out;
            }
            Stmt::Loop(a, b, _) => return self.looped(a, b, s, Iteration::Loop),
            Stmt::Walk { body, .. } => return self.looped(body, &[], s, Iteration::Fields),
            Stmt::Region {
                target,
                args,
                var,
                lend,
                body,
                ..
            } => {
                self.target(target, &mut s);
                self.args(args, &mut s);
                if *lend {
                    // A lender runs its caller exactly once (R05.6.3).
                    // Break and continue still target the enclosing loop.
                    s.bind::<T>(*var, self.lent, None);
                    return self.block(body, Some(s));
                }
                return self.looped(body, &[], s, Iteration::Yield(*var));
            }
        }
        Some(s)
    }

    /// At a fixed point, a loop can only exit through a break. A fields
    /// walk or a generator may also finish before any turn, including the first.
    fn looped<T: IrStage>(
        &mut self,
        a: &[Stmt<T>],
        b: &[Stmt<T>],
        s: Locals,
        kind: Iteration,
    ) -> State {
        let mut entry = s.clone();
        loop {
            self.exits.push(Exits::default());
            let mut turn = entry.clone();
            if let Iteration::Yield(var) = kind {
                turn.bind::<T>(var, self.lent, None);
            }
            let body = self.block(a, Some(turn));
            let cont = self.exits.last_mut().and_then(|x| x.conts.take());
            let step = self.block(b, join(body, cont));
            let exits = self.exits.pop().unwrap_or_default();
            let next = join(Some(s.clone()), join(step, exits.conts)).unwrap_or_default();
            if next == entry {
                return match kind {
                    Iteration::Loop => exits.breaks,
                    Iteration::Fields | Iteration::Yield(_) => join(Some(entry), exits.breaks),
                };
            }
            entry = next;
        }
    }

    fn expr<T: IrStage>(&mut self, e: &Expr<T>, s: &mut Locals) {
        match &e.kind {
            EK::Move(p) => {
                self.read(p, s);
                s.invalidate(p);
                if let Place::Local(l) = p {
                    mark(&mut s.missing, *l, RELEASED);
                }
            }
            EK::Copy(p) | EK::AddrOf(p) | EK::Lent(p) | EK::Tag(p) | EK::Pass(p, ..) => {
                self.read(p, s)
            }
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| self.expr(x, s)),
            EK::WalkBuild { each, .. } => self.expr(each, s),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.expr(x, s),
            EK::Intr(_, xs, _) => self.args(xs, s),
            EK::Call(t, xs, _) => {
                self.target(t, s);
                self.args(xs, s);
            }
            EK::CallValue(g, xs, _) => {
                self.expr(g, s);
                self.args(xs, s);
            }
            EK::Int(_)
            | EK::F64(_)
            | EK::TypeValue(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..) => {}
        }
    }

    fn args<T: IrStage>(&mut self, xs: &[Arg<T>], s: &mut Locals) {
        for a in xs {
            match a {
                Arg::Value(e) => self.expr(e.as_ref(), s),
                Arg::View(p) | Arg::Lend(p) => self.read(p, s),
            }
        }
        // The call can write its mutable arguments after evaluating all arguments.
        for a in xs {
            if let Arg::Lend(p) = a {
                s.invalidate(p);
            }
        }
    }

    fn target<T: IrStage>(&mut self, t: &Target<T>, s: &mut Locals) {
        if let Target::Value(e) = t {
            self.expr(e, s);
        }
    }

    fn read<T: IrStage>(&mut self, p: &Place<T>, s: &Locals) {
        match p {
            Place::Local(l) => {
                if let Some(&missing) = s.missing.get(*l) {
                    if missing & STALE != 0 {
                        self.out.stale.insert(*l);
                    }
                    if missing & UNSET != 0 {
                        self.out.unset.insert(*l);
                    }
                    if missing & RELEASED != 0 {
                        self.out.released.insert(*l);
                    }
                }
            }
            Place::Global(_) | Place::Named(_) => {}
            Place::Slot(b, i) => {
                self.read(b, s);
                self.read(&Place::<T>::Local(*i), s);
            }
            Place::Field(b, _)
            | Place::Variant(b, _)
            | Place::Deref(b)
            | Place::Through(b)
            | Place::Walked(_, b, _) => self.read(b, s),
        }
    }
}
