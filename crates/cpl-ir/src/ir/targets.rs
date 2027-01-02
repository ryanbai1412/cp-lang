//! The calls' targets in a body, for link to renumber an instance's calls.
use super::*;

/// Calls `f` on every call's target in `b`, a region's too, outermost first.
pub fn visit_targets<T: IrStage>(b: &mut [Stmt<T>], f: &mut impl FnMut(&mut Target<T>)) {
    visit_calls(b, &mut |t, _| f(t))
}

/// Like `visit_targets`, also giving the arguments at each call, including region calls.
pub fn visit_calls<T: IrStage>(b: &mut [Stmt<T>], f: &mut impl FnMut(&mut Target<T>, &[Arg<T>])) {
    for s in b {
        match s {
            Stmt::Let(_, e) | Stmt::Assign(_, e) => expr(e, f),
            Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) | Stmt::Check { cond: e, .. } => {
                expr(e, f)
            }
            Stmt::Return(e) => e.iter_mut().for_each(|e| expr(e, f)),
            Stmt::If(c, x, y) => {
                expr(c, f);
                visit_calls(x, f);
                visit_calls(y, f);
            }
            Stmt::Loop(x, y, _) => {
                visit_calls(x, f);
                visit_calls(y, f);
            }
            Stmt::Walk { body, .. } => visit_calls(body, f),
            Stmt::Switch(c, arms) => {
                expr(c, f);
                arms.iter_mut().for_each(|a| visit_calls(a, f));
            }
            Stmt::Region {
                target: t,
                args: xs,
                body,
                ..
            } => {
                target(t, xs, f);
                args(xs, f);
                visit_calls(body, f);
            }
            Stmt::Event(EventPoint { vals: xs, .. }) => xs.iter_mut().for_each(|x| expr(x, f)),
            Stmt::LendOut(_) | Stmt::Drop(_) | Stmt::Break | Stmt::Continue => {}
        }
    }
}

fn target<T: IrStage>(
    t: &mut Target<T>,
    xs: &[Arg<T>],
    f: &mut impl FnMut(&mut Target<T>, &[Arg<T>]),
) {
    f(t, xs);
    if let Target::Value(e) = t {
        expr(e, f);
    }
}

fn args<T: IrStage>(xs: &mut [Arg<T>], f: &mut impl FnMut(&mut Target<T>, &[Arg<T>])) {
    for a in xs {
        if let Arg::Value(v) = a {
            expr(v.as_mut(), f);
        }
    }
}

fn expr<T: IrStage>(e: &mut Expr<T>, f: &mut impl FnMut(&mut Target<T>, &[Arg<T>])) {
    match &mut e.kind {
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter_mut().for_each(|x| expr(x, f)),
        EK::WalkBuild { each, .. } => expr(each, f),
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => expr(x, f),
        EK::Intr(_, xs, _) => args(xs, f),
        EK::Call(t, xs, _) => {
            target(t, xs, f);
            args(xs, f);
        }
        EK::CallValue(g, xs, _) => {
            expr(g, f);
            args(xs, f);
        }
        EK::Copy(_)
        | EK::Move(_)
        | EK::Pass(..)
        | EK::AddrOf(_)
        | EK::Lent(_)
        | EK::Tag(_)
        | EK::Int(_)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every call's target is visited, one in another call's argument and in a branch too, so
    /// link can renumber an instance's calls.
    #[test]
    fn every_target_is_visited_once() {
        let call = |i, args| Expr {
            kind: EK::<Ty>::Call(Target::Inst(i), args, 0),
            ty: Ty::Unit,
            site: Site::default(),
        };
        let inner = call(1, vec![]);
        let outer = call(0, vec![Arg::read(inner)]);
        let mut b = vec![Stmt::If(outer, vec![Stmt::Expr(call(2, vec![]))], vec![])];
        visit_targets(&mut b, &mut |t| {
            if let Target::Inst(i) = t {
                *i += 10;
            }
        });
        let mut seen = Vec::new();
        visit_targets(&mut b, &mut |t| {
            if let Target::Inst(i) = t {
                seen.push(*i);
            }
        });
        assert_eq!(seen, vec![10, 11, 12]);
    }
}
