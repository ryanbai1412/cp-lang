//! Prove that an immediately consumed view stays valid across a call.
use super::*;

/// A reader can neither replace its caller's storage nor return a loan.
/// Internal helpers can return views. Only the final result must be plain.
/// Unresolved calls and back edges have no proof and keep their snapshots.
pub(super) fn analyze(fs: &[Func<CTy>], p: &Program) -> Vec<bool> {
    let mut safe = vec![false; fs.len()];
    for i in cpl_ir::run::CallOrder::new(p, fs).postorder {
        safe[i] = local_writes_only(&fs[i], &safe);
    }
    for (ok, f) in safe.iter_mut().zip(fs) {
        *ok = *ok && p.plain(&f.ret);
    }
    safe
}

fn local_writes_only(f: &Func<CTy>, safe: &[bool]) -> bool {
    if f.fast.is_some() || f.region.is_some() || f.params.iter().any(|&(_, m)| m == Mode::Mut) {
        return false;
    }
    let writes = borrow::any_stmt(&f.body, &mut |s| match s {
        Stmt::Assign(p, _) | Stmt::Drop(p) => !matches!(p, Place::Local(_)),
        Stmt::Region { .. } | Stmt::Yield(_) | Stmt::LendOut(_) => true,
        Stmt::Walk { gen, .. } => match *gen {},
        Stmt::Let(..)
        | Stmt::Expr(_)
        | Stmt::If(..)
        | Stmt::Loop(..)
        | Stmt::Switch(..)
        | Stmt::Break
        | Stmt::Continue
        | Stmt::Return(_)
        | Stmt::Check { .. }
        | Stmt::Event(_)
        | Stmt::Fact(_) => false,
    });
    !writes
        && !borrow::any_expr(&f.body, &mut |e| match &e.kind {
            EK::Call(Target::Inst(i), args, _) => {
                !safe[*i] || args.iter().any(|a| matches!(a, Arg::Lend(_)))
            }
            EK::Call(..) | EK::CallValue(..) | EK::AddrOf(_) | EK::Pass(..) => true,
            EK::Intr(op, _, _) => op.effectful(),
            EK::Move(p) => !matches!(p, Place::Local(_)),
            EK::WalkBuild { gen, .. } => match *gen {},
            EK::Kept(gen, ..) => match *gen {},
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Unit
            | EK::Copy(_)
            | EK::Lent(_)
            | EK::Text(_)
            | EK::MakeStruct(_)
            | EK::MakeClosure(_)
            | EK::Inject(_)
            | EK::Widen(_)
            | EK::MakeUnion(..)
            | EK::Tag(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..) => false,
        })
}

fn read_arg(arg: &Arg<CTy>) -> bool {
    match arg {
        Arg::View(_) => true,
        Arg::Value(v) => {
            pure(v)
                && !borrow::any_in(v, &mut |e| {
                    matches!(e.kind, EK::Move(_) | EK::Pass(..) | EK::AddrOf(_))
                })
        }
        Arg::Lend(_) => false,
    }
}

pub(super) fn consumes(e: &Expr<CTy>, slot: usize, readers: &[bool]) -> bool {
    if let EK::Call(Target::Inst(i), args, _) = &e.kind {
        return readers[*i]
            && args.iter().all(read_arg)
            && args
                .iter()
                .any(|a| matches!(a, Arg::View(p) if p.local() == Some(slot)));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    #[test]
    fn a_caller_needs_proof_for_every_callee() {
        let call = |target| Stmt::Expr(e(EK::Call(Target::Inst(target), vec![], 0)));
        let caller = func(vec![call(0), call(1)]);
        assert!(local_writes_only(&caller, &[true, true]));
        // Both a known write and a yet-unproven back edge are unsafe.
        assert!(!local_writes_only(&caller, &[false, true]));
        assert!(!local_writes_only(&caller, &[true, false]));
    }

    #[test]
    fn a_reader_can_update_a_counter_but_not_a_capture_or_a_global() {
        let update = |p| func(vec![Stmt::Assign(p, e(EK::Bool(true)))]);
        let local = Place::Local(0);
        assert!(local_writes_only(&update(local.clone()), &[]));
        assert!(!local_writes_only(&update(Place::Global(0)), &[]));
        let capture = Place::Deref(Box::new(local.clone()));
        assert!(!local_writes_only(&update(capture), &[]));
        let mut parameter = update(local);
        parameter.params.push((0, Mode::Mut));
        assert!(!local_writes_only(&parameter, &[]));
    }
}
