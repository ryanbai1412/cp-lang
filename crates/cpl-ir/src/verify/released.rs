//! Owned IR's release rule: a local a `move` or `drop` released holds no value until it is set
//! again, so no path reads it in between (contract 5's raw IR on). Flow-sensitive: an `if`
//! joins its arms (released on either), a loop runs to a fixed point, and nothing runs after a
//! `return`, `break`, `continue`, an always-failing check or a switch of no arm.
use crate::ir::{Arg, EventPoint, Expr, Func, IrStage, Place, Stmt, Target, EK};
use std::collections::BTreeSet;

/// Per local, whether it is released here; `None` where nothing runs.
type State = Option<Vec<bool>>;

/// The locals of `f` some path reads after a release, each once.
pub(super) fn faults<T: IrStage>(f: &Func<T>) -> BTreeSet<usize> {
    let mut r = Released::default();
    r.block(&f.body, Some(vec![false; f.locals.len()]));
    r.out
}

#[derive(Default)]
struct Released {
    out: BTreeSet<usize>,
    exits: Vec<Exits>,
}

/// What reaches the innermost loop's or region's exit (`break`) and its step (`continue`).
#[derive(Default)]
struct Exits {
    brk: State,
    cont: State,
}

fn join(a: State, b: State) -> State {
    match (a, b) {
        (None, s) | (s, None) => s,
        (Some(a), Some(b)) => Some(a.iter().zip(&b).map(|(x, y)| *x || *y).collect()),
    }
}

fn mark(s: &mut [bool], l: usize, released: bool) {
    if let Some(x) = s.get_mut(l) {
        *x = released;
    }
}

impl Released {
    fn block<T: IrStage>(&mut self, b: &[Stmt<T>], s: State) -> State {
        b.iter().try_fold(s?, |s, st| self.stmt(st, s))
    }

    fn stmt<T: IrStage>(&mut self, st: &Stmt<T>, mut s: Vec<bool>) -> State {
        match st {
            Stmt::Let(l, e) => {
                self.expr(e, &mut s);
                mark(&mut s, *l, false);
            }
            Stmt::Assign(p, e) => {
                self.expr(e, &mut s);
                match p {
                    Place::Local(l) => mark(&mut s, *l, false),
                    p => self.read(p, &s),
                }
            }
            Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) => self.expr(e, &mut s),
            Stmt::Event(EventPoint { vals, .. }) => vals.iter().for_each(|e| self.expr(e, &mut s)),
            Stmt::LendOut(p) => self.read(p, &s),
            Stmt::Drop(Place::Local(l)) => mark(&mut s, *l, true),
            Stmt::Drop(p) => self.read(p, &s),
            Stmt::Return(e) => {
                e.iter().for_each(|e| self.expr(e, &mut s));
                return None;
            }
            Stmt::Break | Stmt::Continue => {
                if let Some(x) = self.exits.last_mut() {
                    let to = if matches!(st, Stmt::Break) {
                        &mut x.brk
                    } else {
                        &mut x.cont
                    };
                    *to = join(to.take(), Some(s));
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
            Stmt::Loop(a, b, _) => return self.looped(a, b, s),
            Stmt::Walk { body, .. } => return self.looped(body, &[], s),
            Stmt::Region {
                target,
                args,
                var,
                body,
                ..
            } => {
                self.target(target, &mut s);
                self.args(args, &mut s);
                mark(&mut s, *var, false);
                self.exits.push(Exits::default());
                let end = self.block(body, Some(s));
                let x = self.exits.pop().unwrap_or_default();
                return join(join(end, x.brk), x.cont);
            }
        }
        Some(s)
    }

    /// A loop's exit: what its `break`s carry once its entry, the state before it joined with
    /// each pass's end, stops growing.
    fn looped<T: IrStage>(&mut self, a: &[Stmt<T>], b: &[Stmt<T>], s: Vec<bool>) -> State {
        let mut entry = s.clone();
        loop {
            self.exits.push(Exits::default());
            let body = self.block(a, Some(entry.clone()));
            let cont = self.exits.last_mut().and_then(|x| x.cont.take());
            let step = self.block(b, join(body, cont));
            let x = self.exits.pop().unwrap_or_default();
            let next = join(Some(s.clone()), join(step, x.cont)).unwrap_or_default();
            if next == entry {
                return x.brk;
            }
            entry = next;
        }
    }

    fn expr<T: IrStage>(&mut self, e: &Expr<T>, s: &mut Vec<bool>) {
        match &e.kind {
            EK::Move(p) => {
                self.read(p, s);
                if let Place::Local(l) = p {
                    mark(s, *l, true);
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

    fn args<T: IrStage>(&mut self, xs: &[Arg<T>], s: &mut Vec<bool>) {
        for a in xs {
            match a {
                Arg::Value(e) => self.expr(e, s),
                Arg::View(p) | Arg::Lend(p) => self.read(p, s),
            }
        }
    }

    fn target<T: IrStage>(&mut self, t: &Target<T>, s: &mut Vec<bool>) {
        if let Target::Value(e) = t {
            self.expr(e, s);
        }
    }

    fn read<T: IrStage>(&mut self, p: &Place<T>, s: &[bool]) {
        match p {
            Place::Local(l) => {
                if s.get(*l) == Some(&true) {
                    self.out.insert(*l);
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
