//! Walks of a fn's body: the types, sets and expressions it names.
use super::*;

/// Calls `ty` on every type a generic fn's locals, result and body name, and `set` on every set
/// argument a call in it names outside a type.
pub fn visit_types<'f>(
    f: &'f Func<Ty>,
    ty: &mut impl FnMut(&'f Ty),
    set: &mut impl FnMut(&'f SetTy),
) {
    f.locals.iter().chain([&f.ret]).for_each(&mut *ty);
    struct Types<A, B> {
        ty: A,
        set: B,
    }
    impl<'f, A: FnMut(&'f Ty), B: FnMut(&'f SetTy)> Walk<'f, Ty> for Types<A, B> {
        fn ty(&mut self, t: &'f Ty) {
            (self.ty)(t);
        }
        fn named(&mut self, r: &'f FnRef) {
            r.targs.iter().for_each(&mut self.ty);
            r.sets.iter().for_each(&mut self.set);
        }
    }
    Types { ty, set }.block(&f.body);
}

/// Calls `ex` on every expression in a generic or linked body, outermost first.
pub fn visit_exprs<'f, T: IrStage>(f: &'f Func<T>, ex: &mut impl FnMut(&'f Expr<T>)) {
    struct Expressions<F>(F);
    impl<'f, T: IrStage + 'f, F: FnMut(&'f Expr<T>)> Walk<'f, T> for Expressions<F> {
        fn expression(&mut self, e: &'f Expr<T>) {
            (self.0)(e);
        }
    }
    Expressions(ex).block(&f.body);
}

/// A walk of a body that reads it: `block` visits every statement in order and every
/// expression outermost first, then its parts in evaluation order. A walk overrides the hooks
/// for what it looks at and never lists the node kinds it passes through, so a new kind is
/// added here once.
pub trait Walk<'f, T: IrStage + 'f> {
    /// Every type a node names.
    fn ty(&mut self, _: &'f T) {}
    /// Every declared fn a call names.
    fn named(&mut self, _: &'f FnRef) {}
    /// Every expression, before its parts.
    fn expression(&mut self, _: &'f Expr<T>) {}
    /// Every region statement's call, before its target, arguments and body.
    fn region(&mut self, _: &'f Target<T>, _: &'f [Arg<T>]) {}

    fn target(&mut self, t: &'f Target<T>) {
        match t {
            Target::Fn(r) => self.named(r),
            Target::Trait {
                args,
                self_ty,
                targs,
                ret,
                ..
            } => {
                args.iter()
                    .chain([self_ty, ret])
                    .chain(targs)
                    .for_each(|t| self.ty(t));
            }
            Target::Value(e) => self.expr(e),
            Target::Case | Target::Inst(_) => {}
        }
    }
    fn args(&mut self, xs: &'f [Arg<T>]) {
        for a in xs {
            if let Arg::Value(e) = a {
                self.expr(e);
            }
        }
    }
    fn expr(&mut self, e: &'f Expr<T>) {
        self.expression(e);
        self.ty(&e.ty);
        match &e.kind {
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| self.expr(x)),
            EK::WalkBuild { of, each, .. } => {
                self.ty(of);
                self.expr(each);
            }
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.expr(x),
            EK::DomLen(t)
            | EK::DomLo(t)
            | EK::DomHeld(t)
            | EK::DomCounted(t)
            | EK::TypeValue(t) => self.ty(t),
            EK::HasBound(t, _, args) => {
                self.ty(t);
                args.iter().for_each(|t| self.ty(t));
            }
            EK::Intr(_, xs, _) => self.args(xs),
            EK::Call(t, xs, _) => {
                self.target(t);
                self.args(xs);
            }
            EK::CallValue(g, xs, _) => {
                self.expr(g);
                self.args(xs);
            }
            EK::Int(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Copy(_)
            | EK::Move(_)
            | EK::Pass(..)
            | EK::AddrOf(_)
            | EK::Lent(_)
            | EK::Text(_)
            | EK::Tag(_) => {}
        }
    }
    fn block(&mut self, b: &'f [Stmt<T>]) {
        for s in b {
            match s {
                Stmt::Let(_, e)
                | Stmt::Assign(_, e)
                | Stmt::Expr(e)
                | Stmt::Yield(e)
                | Stmt::Fact(e)
                | Stmt::Check { cond: e, .. } => self.expr(e),
                Stmt::Return(e) => e.iter().for_each(|e| self.expr(e)),
                Stmt::If(c, x, y) => {
                    self.expr(c);
                    self.block(x);
                    self.block(y);
                }
                Stmt::Loop(x, y, _) => {
                    self.block(x);
                    self.block(y);
                }
                Stmt::Walk { of, body, .. } => {
                    self.ty(of);
                    self.block(body);
                }
                Stmt::Switch(c, arms) => {
                    self.expr(c);
                    arms.iter().for_each(|a| self.block(a));
                }
                Stmt::Region {
                    target, args, body, ..
                } => {
                    self.region(target, args);
                    self.target(target);
                    self.args(args);
                    self.block(body);
                }
                Stmt::Event(EventPoint { vals, .. }) => vals.iter().for_each(|x| self.expr(x)),
                Stmt::LendOut(_) | Stmt::Drop(_) | Stmt::Break | Stmt::Continue => {}
            }
        }
    }
}
