use crate::shape::Stage;
use cpl_next_ir::ir::{Arg, Expr, Stmt, Target, EK};

/// Every call in a body: its target, and the fn value it calls through.
type Calls<'b, T> = dyn FnMut(&'b Target<T>, Option<&'b Expr<T>>) + 'b;
/// Every call in `b`; a call of a fn value is `Target::Case` with the value.
pub(crate) fn calls_in<'b, T: Stage>(b: &'b [Stmt<T>], f: &mut Calls<'b, T>) {
    fn args<'b, T: Stage>(xs: &'b [Arg<T>], f: &mut Calls<'b, T>) {
        for a in xs {
            if let Arg::Value(v) = a {
                expr(v, f)
            }
        }
    }
    fn expr<'b, T: Stage>(e: &'b Expr<T>, f: &mut Calls<'b, T>) {
        match &e.kind {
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
            _ => {}
        }
    }
    for s in b {
        match s {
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
            Stmt::Event(cpl_next_ir::ir::EventPoint { vals: xs, .. }) => {
                xs.iter().for_each(|x| expr(x, f))
            }
            Stmt::Break | Stmt::Continue | Stmt::LendOut(_) | Stmt::Drop(_) => {}
        }
    }
}
