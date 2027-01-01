//! A reachable read requires a local to have a value on every incoming path.
//! Track both reasons it can be missing in the same traversal, even when
//! different branches give different reasons. None means no path reaches here.
use crate::ir::{Arg, EventPoint, Exits, Expr, Func, IrStage, Place, Stmt, Target, EK};
use std::collections::BTreeSet;

const AVAILABLE: u8 = 0;
const UNSET: u8 = 1;
const RELEASED: u8 = 2;
type State = Option<Vec<u8>>;

#[derive(Default)]
pub(super) struct Faults {
    pub unset: BTreeSet<usize>,
    pub released: BTreeSet<usize>,
}

pub(super) fn faults<T: IrStage>(f: &Func<T>) -> Faults {
    let mut initial = vec![UNSET; f.locals.len()];
    for &(l, _) in &f.params {
        mark(&mut initial, l, AVAILABLE);
    }
    let mut flow = Flow::default();
    flow.block(&f.body, Some(initial));
    flow.out
}

#[derive(Default)]
struct Flow {
    out: Faults,
    exits: Vec<Exits<Vec<u8>>>,
}

enum Iteration {
    Loop,
    Fields,
    Yield(usize),
}

fn combine(mut left: Vec<u8>, right: Vec<u8>) -> Vec<u8> {
    for (slot, other) in left.iter_mut().zip(right) {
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

impl Flow {
    fn block<T: IrStage>(&mut self, b: &[Stmt<T>], s: State) -> State {
        b.iter().try_fold(s?, |s, st| self.stmt(st, s))
    }

    fn stmt<T: IrStage>(&mut self, st: &Stmt<T>, mut s: Vec<u8>) -> State {
        match st {
            Stmt::Let(l, e) => {
                self.expr(e, &mut s);
                mark(&mut s, *l, AVAILABLE);
            }
            Stmt::Assign(p, e) => {
                self.expr(e, &mut s);
                match p {
                    Place::Local(l) => mark(&mut s, *l, AVAILABLE),
                    p => self.read(p, &s),
                }
            }
            Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) => self.expr(e, &mut s),
            Stmt::Event(EventPoint { vals, .. }) => vals.iter().for_each(|e| self.expr(e, &mut s)),
            Stmt::LendOut(p) => self.read(p, &s),
            Stmt::Drop(Place::Local(l)) => mark(&mut s, *l, RELEASED),
            Stmt::Drop(p) => self.read(p, &s),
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
                    mark(&mut s, *var, AVAILABLE);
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
        s: Vec<u8>,
        kind: Iteration,
    ) -> State {
        let mut entry = s.clone();
        loop {
            self.exits.push(Exits::default());
            let mut turn = entry.clone();
            if let Iteration::Yield(var) = kind {
                mark(&mut turn, var, AVAILABLE);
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

    fn expr<T: IrStage>(&mut self, e: &Expr<T>, s: &mut Vec<u8>) {
        match &e.kind {
            EK::Move(p) => {
                self.read(p, s);
                if let Place::Local(l) = p {
                    mark(s, *l, RELEASED);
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

    fn args<T: IrStage>(&mut self, xs: &[Arg<T>], s: &mut Vec<u8>) {
        for a in xs {
            match a {
                Arg::Value(e) => self.expr(e, s),
                Arg::View(p) | Arg::Lend(p) => self.read(p, s),
            }
        }
    }

    fn target<T: IrStage>(&mut self, t: &Target<T>, s: &mut Vec<u8>) {
        if let Target::Value(e) = t {
            self.expr(e, s);
        }
    }

    fn read<T: IrStage>(&mut self, p: &Place<T>, s: &[u8]) {
        match p {
            Place::Local(l) => {
                if let Some(&missing) = s.get(*l) {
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
