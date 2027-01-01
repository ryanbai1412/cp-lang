//! Replace a call whose entire body is one non-faulting scalar expression.
//! Read only the original bodies so expansion is bounded and independent
//! of instance order. The caller keeps its original stack charge.
use super::*;

pub(super) fn inline(f: &mut Func<CTy>, fs: &[Func<CTy>], stack: &Stack, p: &Program) {
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        for stmt in block {
            let (Stmt::Let(_, e) | Stmt::Assign(Place::Local(_), e) | Stmt::Return(Some(e))) = stmt
            else {
                continue;
            };
            let EK::Call(Target::Inst(i), args, site) = &e.kind else {
                continue;
            };
            if stack.checked(*i) || f.origins[*site as usize] != 0 {
                continue;
            }
            if let Some(value) = result(&fs[*i], args, |ty| p.plain(ty)) {
                e.kind = value;
            }
        }
    });
}

// A parameter can be repeated or unused. Even an unused argument must
// have no effects, including a storage clone or an indexed access.
pub(super) fn direct(a: &Arg<CTy>, plain: &dyn Fn(&CTy) -> bool) -> bool {
    match a {
        Arg::View(p) => by_fields(p),
        Arg::Lend(_) => false,
        Arg::Value(e) => direct_value(e, plain),
    }
}

fn direct_value(e: &Expr<CTy>, plain: &dyn Fn(&CTy) -> bool) -> bool {
    if let EK::Copy(p) = &e.kind {
        return by_fields(p) && plain(&e.ty);
    }
    // A function value is a tagged closure. Inspect the captures too:
    // even a plain closure may compute a capture with side effects.
    if let EK::MakeUnion(_, member) = &e.kind {
        return direct_value(member, plain);
    }
    if let EK::MakeClosure(xs) = &e.kind {
        return xs.iter().all(|x| direct_value(x, plain));
    }
    matches!(e.kind, EK::Bool(_) | EK::Int(_) | EK::Unit)
}

fn result(f: &Func<CTy>, args: &[Arg<CTy>], plain: impl Fn(&CTy) -> bool) -> Option<EK<CTy>> {
    let Some((Stmt::Return(Some(value)), prefix)) = f.body.split_last() else {
        return None;
    };
    if f.fast.is_some()
        || f.region.is_some()
        || !f.drops.is_empty()
        || !args.iter().all(|a| direct(a, &plain))
    {
        return None;
    }
    // A hidden scalar parameter may have been saved to a local before
    // use. Substitute only an exact alias, never a computed operand.
    if prefix.is_empty() {
        return scalar_expr(&f.params, args, value);
    }
    let [Stmt::Let(l, input)] = prefix else {
        return None;
    };
    let EK::Copy(Place::Local(param)) = input.kind else {
        return None;
    };
    if !scalar(&input.ty) || f.locals[param] != input.ty || f.locals[*l] != input.ty {
        return None;
    }
    let mut params = f.params.clone();
    let k = params.iter().position(|&(p, _)| p == param)?;
    params[k].0 = *l;
    scalar_expr(&params, args, value)
}

/// Substitute direct arguments into a non-faulting scalar expression.
/// The caller must rule out argument evaluation effects before substitution.
pub(super) fn scalar_expr(
    params: &[(usize, Mode)],
    args: &[Arg<CTy>],
    value: &Expr<CTy>,
) -> Option<EK<CTy>> {
    if !operands::read(value, 2) {
        return None;
    }
    if let EK::Intr(op, operands, _) = &value.kind {
        let mut inputs = operands.clone();
        for input in &mut inputs {
            let Arg::Value(x) = input else {
                return None;
            };
            x.kind = atom(params, args, x)?;
            x.site = 0;
        }
        return Some(EK::Intr(*op, inputs, 0));
    }
    atom(params, args, value)
}

pub(super) fn atom(params: &[(usize, Mode)], args: &[Arg<CTy>], x: &Expr<CTy>) -> Option<EK<CTy>> {
    if matches!(x.kind, EK::Bool(_) | EK::Int(_)) {
        return Some(x.kind.clone());
    }
    let EK::Copy(p) = &x.kind else {
        return None;
    };
    if !by_fields(p) {
        return None;
    }
    let Some(l) = p.local() else {
        return Some(x.kind.clone());
    };
    let k = params.iter().position(|&(param, _)| param == l)?;
    let base = match args.get(k)? {
        Arg::View(place) => place,
        Arg::Value(e) => {
            if *p == Place::Local(l) && e.ty == x.ty {
                return Some(e.kind.clone());
            }
            let EK::Copy(place) = &e.kind else {
                return None;
            };
            place
        }
        Arg::Lend(_) => return None,
    };
    let mut field = p.clone();
    *field.root_mut() = base.clone();
    Some(EK::Copy(field))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};
    use cpl_ty::intr::Intr;

    #[test]
    fn rebase_fields_on_the_actual_argument_and_reset_callee_sites() {
        let field = |base| Place::Field(Box::new(base), 1);
        let negated = |base, site| {
            let mut x = e(EK::Copy(field(base)));
            x.site = site;
            EK::Intr(Intr::Not, vec![Arg::Value(x)], site)
        };
        let mut f = func(vec![Stmt::Return(Some(e(negated(Place::Local(1), 2))))]);
        f.params = vec![(1, Mode::Read)];
        let p = field(Place::Global(3));
        let args = [Arg::View(p.clone())];
        assert_eq!(result(&f, &args, |_| false), Some(negated(p, 0)));
        f.drops.push(1);
        assert_eq!(result(&f, &args, |_| true), None);
    }

    #[test]
    fn keep_unused_arguments_that_can_move_clone_or_fault() {
        let mut f = func(vec![Stmt::Return(Some(e(EK::Bool(true))))]);
        f.params = vec![(0, Mode::Read)];
        let p = Place::Local(0);
        for arg in [
            Arg::Lend(p.clone()),
            Arg::View(Place::Slot(Box::new(p.clone()), 1)),
            Arg::Value(e(EK::Move(p.clone()))),
            Arg::Value(e(EK::MakeClosure(vec![e(EK::Move(p.clone()))]))),
            Arg::Value(e(EK::Copy(p))),
            Arg::Value(e(EK::Call(Target::Inst(0), vec![], 0))),
        ] {
            assert_eq!(result(&f, &[arg], |_| false), None);
        }
        let args = [Arg::Value(e(EK::Bool(false)))];
        assert_eq!(result(&f, &args, |_| true), Some(EK::Bool(true)));
    }
}
