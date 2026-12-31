use cpl_ir::ir::{Arg, Expr, Stmt, Target, EK};
use cpl_ty::ty::Ty;

/// Every call in a body: its target, and the fn value it calls through.
type Calls<'b> = dyn FnMut(&'b Target<Ty>, Option<&'b Expr<Ty>>) + 'b;
/// Every call in `b`; a call of a fn value is `Target::Case` with the value.
fn args<'b>(xs: &'b [Arg<Ty>], f: &mut Calls<'b>) {
    for a in xs {
        if let Arg::Value(v) = a {
            expr(v, f)
        }
    }
}
fn expr<'b>(e: &'b Expr<Ty>, f: &mut Calls<'b>) {
    match &e.kind {
        EK::WalkBuild { each, .. } => expr(each, f),
        EK::Call(t, xs, _) => {
            f(t, None);
            args(xs, f)
        }
        EK::Intr(_, xs, _) => args(xs, f),
        EK::CallValue(c, xs, _) => {
            f(&const { Target::Case }, Some(c));
            expr(c, f);
            args(xs, f)
        }
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| expr(x, f)),
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => expr(x, f),
        EK::Int(_)
        | EK::TypeValue(_)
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
        | EK::Tag(_)
        | EK::DomLen(_)
        | EK::DomLo(_)
        | EK::DomHeld(_)
        | EK::DomCounted(_)
        | EK::HasBound(..) => {}
    }
}
pub(crate) fn calls_in<'b>(b: &'b [Stmt<Ty>], f: &mut Calls<'b>) {
    for s in b {
        match s {
            Stmt::Walk { body, .. } => calls_in(body, f),
            Stmt::Let(_, e)
            | Stmt::Assign(_, e)
            | Stmt::Expr(e)
            | Stmt::Yield(e)
            | Stmt::Fact(e) => expr(e, f),
            Stmt::Return(e) => e.iter().for_each(|e| expr(e, f)),
            Stmt::Check { cond, .. } => expr(cond, f),
            Stmt::If(c, a, b2) => {
                expr(c, f);
                calls_in(a, f);
                calls_in(b2, f);
            }
            Stmt::Loop(a, b2, _) => {
                calls_in(a, f);
                calls_in(b2, f);
            }
            Stmt::Switch(c, arms) => {
                expr(c, f);
                arms.iter().for_each(|a| calls_in(a, f));
            }
            Stmt::Region {
                target,
                args: xs,
                body,
                ..
            } => {
                f(target, None);
                args(xs, f);
                calls_in(body, f);
            }
            Stmt::Event(cpl_ir::ir::EventPoint { vals: xs, .. }) => {
                xs.iter().for_each(|x| expr(x, f))
            }
            Stmt::Break | Stmt::Continue | Stmt::LendOut(_) | Stmt::Drop(_) => {}
        }
    }
}

/// Every call in `b`, with its target and arguments.
pub(crate) fn each_call(b: &[Stmt<Ty>], f: &mut impl FnMut(&Target<Ty>, &[Arg<Ty>])) {
    fn ex(e: &Expr<Ty>, f: &mut impl FnMut(&Target<Ty>, &[Arg<Ty>])) {
        match &e.kind {
            EK::Call(t, args, _) => {
                f(t, args);
                if let Target::Value(v) = t {
                    ex(v, f);
                }
                args.iter().for_each(|a| arg(a, f));
            }
            EK::Intr(_, args, _) => args.iter().for_each(|a| arg(a, f)),
            EK::CallValue(c, xs, _) => {
                ex(c, f);
                xs.iter().for_each(|a| arg(a, f));
            }
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| ex(x, f)),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => ex(x, f),
            EK::WalkBuild { each, .. } => ex(each, f),
            EK::Int(_)
            | EK::TypeValue(_)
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
            | EK::Tag(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..) => {}
        }
    }
    fn arg(a: &Arg<Ty>, f: &mut impl FnMut(&Target<Ty>, &[Arg<Ty>])) {
        if let Arg::Value(v) = a {
            ex(v, f);
        }
    }
    for s in b {
        match s {
            Stmt::Walk { body, .. } => each_call(body, f),
            Stmt::Let(_, e)
            | Stmt::Assign(_, e)
            | Stmt::Expr(e)
            | Stmt::Yield(e)
            | Stmt::Fact(e)
            | Stmt::Check { cond: e, .. } => ex(e, f),
            Stmt::Return(e) => e.iter().for_each(|e| ex(e, f)),
            Stmt::Event(cpl_ir::ir::EventPoint { vals: es, .. }) => {
                es.iter().for_each(|e| ex(e, f))
            }
            Stmt::If(c, a, b) => {
                ex(c, f);
                each_call(a, f);
                each_call(b, f);
            }
            Stmt::Loop(a, b, _) => {
                each_call(a, f);
                each_call(b, f);
            }
            Stmt::Switch(c, arms) => {
                ex(c, f);
                arms.iter().for_each(|a| each_call(a, f));
            }
            Stmt::Region {
                target, args, body, ..
            } => {
                f(target, args);
                args.iter().for_each(|a| arg(a, f));
                each_call(body, f);
            }
            Stmt::Break | Stmt::Continue | Stmt::LendOut(_) | Stmt::Drop(_) => {}
        }
    }
}
