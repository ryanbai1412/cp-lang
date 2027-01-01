//! Fold a scalar temporary into the very next operation or call. C++ may
//! evaluate arguments in any order, so every argument must be a read or a
//! reference to a place. Only the outer operation may trap or have effects.
use super::*;

// Keep generated expressions shallow even for long chains of bindings.
const MAX_DEPTH: usize = 8;

pub(super) fn simplify(f: &mut Func<CTy>, fs: &[Func<CTy>]) {
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    borrow::rewrite_blocks(&mut f.body, &|block| {
        let mut out = Vec::with_capacity(block.len());
        for mut stmt in block.drain(..) {
            // Try only the nearest binding so work stays linear in the arity.
            if let Some(Stmt::Let(l, value)) = out.last_mut() {
                if uses[*l] == 2
                    && f.locals[*l] == value.ty
                    && read(value, MAX_DEPTH)
                    && substitute(&mut stmt, fs, *l, value)
                {
                    out.pop();
                }
            }
            out.push(stmt);
        }
        *block = out;
    });
}

fn read(e: &Expr<CTy>, depth: usize) -> bool {
    if depth == 0 || !scalar(&e.ty) || e.ty == CTy::F64 {
        return false;
    }
    if let EK::Intr(op, args, _) = &e.kind {
        return ops::on_scalars(*op)
            && !ops::can_fault(*op)
            && !op.effectful()
            && args
                .iter()
                .all(|a| matches!(a, Arg::Value(x) if read(x, depth - 1)));
    }
    matches!(e.kind, EK::Copy(_) | EK::Tag(_) | EK::Bool(_))
        || matches!(e.kind, EK::Int(_)) && matches!(e.ty, CTy::Int | CTy::Dom(_))
}

fn substitute(s: &mut Stmt<CTy>, fs: &[Func<CTy>], l: usize, value: &mut Expr<CTy>) -> bool {
    let (Stmt::Let(_, e)
    | Stmt::Assign(Place::Local(_), e)
    | Stmt::Expr(e)
    | Stmt::If(e, ..)
    | Stmt::Return(Some(e))) = s
    else {
        return false;
    };
    let (args, callee) = if let EK::Call(Target::Inst(i), args, _) = &mut e.kind {
        (args, Some(&fs[*i]))
    } else if let EK::Intr(op, args, _) = &mut e.kind {
        if !ops::on_scalars(*op) {
            return false;
        }
        (args, None)
    } else {
        return false;
    };
    if args
        .iter()
        .any(|a| matches!(a, Arg::Value(x) if !read(x, MAX_DEPTH)))
    {
        return false;
    }
    for (k, arg) in args.iter_mut().enumerate() {
        let Arg::Value(x) = arg else { continue };
        if x.kind != EK::Copy(Place::Local(l)) || x.ty != value.ty {
            continue;
        }
        // A reference could observe writes by the callee instead of the
        // original snapshot. Fast calls have their own intrinsic lowering.
        if let Some(g) = callee {
            if g.fast.is_some() || g.params[k].1.lent() || g.views.get(k) == Some(&true) {
                return false;
            }
        }
        std::mem::swap(x, value);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};
    use cpl_ty::intr::Intr;

    fn int(kind: EK<CTy>) -> Expr<CTy> {
        Expr {
            ty: CTy::Int,
            ..e(kind)
        }
    }

    fn pair(x: Expr<CTy>, y: Expr<CTy>) -> Vec<Arg<CTy>> {
        vec![Arg::Value(x), Arg::Value(y)]
    }

    #[test]
    fn only_the_outer_operation_can_fault() {
        let local = int(EK::Copy(Place::Local(0)));
        let one = int(EK::Int(1));
        let binary = |op, x, y| int(EK::Intr(op, pair(x, y), 0));
        let sum = binary(Intr::AddWrap, one.clone(), one.clone());
        let div = binary(Intr::Div, one.clone(), int(EK::Int(0)));
        for (left, right, fold) in [
            (sum.clone(), one.clone(), true),
            (sum.clone(), local.clone(), false),
            (sum, div.clone(), false),
            (div, one, false),
        ] {
            let result = binary(Intr::Sub, local.clone(), right.clone());
            let mut f = func(vec![Stmt::Let(0, left.clone()), Stmt::Return(Some(result))]);
            let before = f.body.clone();
            simplify(&mut f, &[]);
            if fold {
                assert_eq!(f.body, [Stmt::Return(Some(binary(Intr::Sub, left, right)))]);
            } else {
                assert_eq!(f.body, before);
            }
        }
    }

    #[test]
    fn a_snapshot_must_not_turn_into_a_reference() {
        let source = int(EK::Copy(Place::Global(0)));
        let call = |x| Stmt::Return(Some(int(EK::Call(Target::Inst(0), vec![Arg::Value(x)], 0))));
        let mut g = func(vec![]);
        g.params = vec![(0, Mode::Read)];
        for viewed in [true, false] {
            g.views = vec![viewed];
            let mut f = func(vec![
                Stmt::Let(0, source.clone()),
                call(int(EK::Copy(Place::Local(0)))),
            ]);
            let before = f.body.clone();
            simplify(&mut f, std::slice::from_ref(&g));
            if viewed {
                assert_eq!(f.body, before);
            } else {
                assert_eq!(f.body, [call(source.clone())]);
            }
        }
    }
}
