use cpl_ir::ir::{Arg, Expr, Stmt, Target, Walk, EK};
use cpl_ty::ty::Ty;

/// Every call in a body: its target, and the fn value it calls through.
type Calls<'b> = dyn FnMut(&'b Target<Ty>, Option<&'b Expr<Ty>>) + 'b;

/// Every call in `b`; a call of a fn value is `Target::Case` with the value.
pub(crate) fn calls_in<'b>(b: &'b [Stmt<Ty>], f: &mut Calls<'b>) {
    struct Each<'a, 'b>(&'a mut Calls<'b>);
    impl<'b> Walk<'b, Ty> for Each<'_, 'b> {
        fn expression(&mut self, e: &'b Expr<Ty>) {
            if let EK::Call(t, ..) = &e.kind {
                (self.0)(t, None);
            } else if let EK::CallValue(c, ..) = &e.kind {
                (self.0)(&const { Target::Case }, Some(c));
            }
        }
        fn region(&mut self, t: &'b Target<Ty>, _: &'b [Arg<Ty>]) {
            (self.0)(t, None);
        }
    }
    Each(f).block(b);
}

/// Every call in `b`, with its target and arguments.
pub(crate) fn each_call(b: &[Stmt<Ty>], f: &mut impl FnMut(&Target<Ty>, &[Arg<Ty>])) {
    struct Each<F>(F);
    impl<'b, F: FnMut(&Target<Ty>, &[Arg<Ty>])> Walk<'b, Ty> for Each<F> {
        fn expression(&mut self, e: &'b Expr<Ty>) {
            if let EK::Call(t, args, _) = &e.kind {
                (self.0)(t, args);
            }
        }
        fn region(&mut self, t: &'b Target<Ty>, args: &'b [Arg<Ty>]) {
            (self.0)(t, args);
        }
    }
    Each(f).block(b);
}
