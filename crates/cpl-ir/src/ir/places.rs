//! Visiting every place a block names, to rename or count them.
use super::*;

/// Calls `f` on what [`visit_places`] visits, in its order, to read a block without owning it.
pub fn read_places<T: IrStage>(b: &[Stmt<T>], f: &mut impl FnMut(&Place<T>)) {
    Read(f).block(b);
}
/// [`read_places`] of one expression.
pub fn read_places_in<T: IrStage>(e: &Expr<T>, f: &mut impl FnMut(&Place<T>)) {
    Read(f).expr(e);
}

struct Read<F>(F);
impl<'f, T: IrStage + 'f, F: FnMut(&Place<T>)> Walk<'f, T> for Read<F> {
    fn place(&mut self, p: &'f Place<T>) {
        (self.0)(p);
        p.indices(|i| (self.0)(&Place::Local(i)));
    }
    fn binds(&mut self, l: usize) {
        (self.0)(&Place::Local(l));
    }
}

pub fn visit_places<T: IrStage>(b: &mut [Stmt<T>], f: &mut impl FnMut(&mut Place<T>)) {
    for s in b {
        match s {
            Stmt::Let(l, e) => {
                local(l, f);
                expr(e, f);
            }
            Stmt::Assign(p, e) => {
                place(p, f);
                expr(e, f);
            }
            Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) | Stmt::Check { cond: e, .. } => {
                expr(e, f)
            }
            Stmt::Return(e) => e.iter_mut().for_each(|e| expr(e, f)),
            Stmt::If(c, x, y) => {
                expr(c, f);
                visit_places(x, f);
                visit_places(y, f);
            }
            Stmt::Loop(x, y, _) => {
                visit_places(x, f);
                visit_places(y, f);
            }
            Stmt::Walk { body, .. } => visit_places(body, f),
            Stmt::Switch(c, arms) => {
                expr(c, f);
                arms.iter_mut().for_each(|a| visit_places(a, f));
            }
            Stmt::Region {
                target: t,
                args: xs,
                var,
                body,
                ..
            } => {
                target(t, f);
                args(xs, f);
                local(var, f);
                visit_places(body, f);
            }
            Stmt::LendOut(p) | Stmt::Drop(p) => place(p, f),
            Stmt::Event(EventPoint { vals: xs, .. }) => xs.iter_mut().for_each(|x| expr(x, f)),
            Stmt::Break | Stmt::Continue => {}
        }
    }
}

fn local<T: IrStage>(l: &mut usize, f: &mut impl FnMut(&mut Place<T>)) {
    let mut p = Place::Local(*l);
    f(&mut p);
    if let Place::Local(x) = p {
        *l = x;
    }
}
/// A place, then the locals its slots index by.
fn place<T: IrStage>(p: &mut Place<T>, f: &mut impl FnMut(&mut Place<T>)) {
    f(p);
    let mut at = p;
    loop {
        at = match at {
            Place::Slot(b, i) => {
                local(i, f);
                b
            }
            Place::Field(b, _)
            | Place::Variant(b, _)
            | Place::Deref(b)
            | Place::Through(b)
            | Place::Walked(_, b, _) => b,
            Place::Local(_) | Place::Global(_) | Place::Named(_) => break,
        };
    }
}
fn args<T: IrStage>(xs: &mut [Arg<T>], f: &mut impl FnMut(&mut Place<T>)) {
    for a in xs {
        match a {
            Arg::Value(v) => expr(v.as_mut(), f),
            Arg::View(p) | Arg::Lend(p) => place(p, f),
        }
    }
}
/// The fn value a call or a walk goes through is read from places like any operand.
fn target<T: IrStage>(t: &mut Target<T>, f: &mut impl FnMut(&mut Place<T>)) {
    match t {
        Target::Value(g) => expr(g, f),
        Target::Fn(_) | Target::Trait { .. } | Target::Case | Target::Inst(_) => {}
    }
}
fn expr<T: IrStage>(e: &mut Expr<T>, f: &mut impl FnMut(&mut Place<T>)) {
    match &mut e.kind {
        EK::Copy(p) | EK::Move(p) | EK::Pass(p, ..) | EK::AddrOf(p) | EK::Lent(p) | EK::Tag(p) => {
            place(p, f)
        }
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter_mut().for_each(|x| expr(x, f)),
        EK::WalkBuild { each, .. } => expr(each, f),
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => expr(x, f),
        EK::Intr(_, xs, _) => args(xs, f),
        EK::Call(t, xs, _) => {
            target(t, f);
            args(xs, f);
        }
        EK::CallValue(g, xs, _) => {
            expr(g, f);
            args(xs, f);
        }
        EK::Int(_)
        | EK::F64(_)
        | EK::Bool(_)
        | EK::Kept(..)
        | EK::Unit
        | EK::Text(_)
        | EK::DomLen(_)
        | EK::DomLo(_)
        | EK::DomHeld(_)
        | EK::DomCounted(_)
        | EK::TypeValue(_)
        | EK::HasBound(..) => {}
    }
}

impl<T: IrStage> Place<T> {
    /// The locals used to address slots, including a store's destination.
    pub(crate) fn indices(&self, mut visit: impl FnMut(usize)) {
        let mut at = self;
        loop {
            at = match at {
                Place::Slot(b, i) => {
                    visit(*i);
                    b
                }
                Place::Field(b, _)
                | Place::Variant(b, _)
                | Place::Deref(b)
                | Place::Through(b)
                | Place::Walked(_, b, _) => b,
                Place::Local(_) | Place::Global(_) | Place::Named(_) => break,
            };
        }
    }
}
