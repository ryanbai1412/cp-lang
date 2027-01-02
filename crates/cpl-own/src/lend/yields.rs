//! A generator can keep a freshly constructed view in its frame for the
//! duration of a synchronous yield. Link presents the declared record to
//! the consumer, so retaining it still copies the backing storage.
use crate::inputs::Cx;
use cpl_ir::ir::{Arg, Expr, Func, Hands, Mode, Passed, Place, Stmt, Target, EK};
use cpl_ty::ty::{ByValue, Ty};

pub(super) fn borrow_views(d: &dyn Cx, f: &mut Func<Ty>) {
    let Some((hands @ Hands::Owned, Ty::Struct(id, args, _))) = &mut f.region else {
        return;
    };
    let [source @ Ty::Param(_)] = args.as_slice() else {
        return;
    };
    if !d.index_view(*id)
        || !d
            .fields(*id)
            .iter()
            .all(|(_, ty)| matches!(ty, Ty::Param(0) | Ty::Int | Ty::Bool))
    {
        return;
    }
    let read = |p| f.params.contains(&(p, Mode::Read)) && f.locals[p] == *source;
    // The handoff convention belongs to the whole instance. Defer every
    // edit until all paths, including early yields, agree on that convention.
    let mut passes = Vec::new();
    if collect(d, &mut f.body, &read, &f.temps, &mut passes) && !passes.is_empty() {
        for view in passes {
            *view = true;
        }
        *hands = Hands::Lent;
    }
}

fn collect<'a>(
    d: &dyn Cx,
    block: &'a mut [Stmt<Ty>],
    read: &dyn Fn(usize) -> bool,
    temps: &[bool],
    passes: &mut Vec<&'a mut bool>,
) -> bool {
    let mut previous = None;
    for stmt in block {
        let before = previous.take();
        match stmt {
            Stmt::Let(slot, e) if temps.get(*slot) == Some(&true) => previous = Some((*slot, e)),
            Stmt::Yield(item) => {
                let Some((slot, call)) = before else {
                    return false;
                };
                if item.kind != EK::Copy(Place::Local(slot)) {
                    return false;
                }
                let Some(view) = source_pass(d, call, read) else {
                    return false;
                };
                passes.push(view);
            }
            Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => {
                if !collect(d, a, read, temps, passes) || !collect(d, b, read, temps, passes) {
                    return false;
                }
            }
            Stmt::Switch(_, arms) => {
                if !arms
                    .iter_mut()
                    .all(|arm| collect(d, arm, read, temps, passes))
                {
                    return false;
                }
            }
            Stmt::Region { .. } | Stmt::Walk { .. } | Stmt::LendOut(_) => return false,
            Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Fact(_) => {}
        }
    }
    true
}

/// Only change the mode of a generic read parameter used to make a
/// descriptor. No other argument can alias it or contribute storage.
fn source_pass<'a>(
    d: &dyn Cx,
    call: &'a mut Expr<Ty>,
    read: &dyn Fn(usize) -> bool,
) -> Option<&'a mut bool> {
    let EK::Call(Target::Fn(target), args, _) = &mut call.kind else {
        return None;
    };
    let (Arg::Value(Passed(ByValue::Read, first)), rest) = args.split_first_mut()? else {
        return None;
    };
    let EK::Pass(Place::Local(p), view, _) = &mut first.kind else {
        return None;
    };
    let id = target.decl;
    if !read(*p)
        || !rest
            .iter()
            .all(|a| matches!(a, Arg::Value(Passed(_, e)) if matches!(e.ty, Ty::Int | Ty::Bool)))
        || !d.declares_lends(id)
        || !d.lends(id).contains(&0)
        || !matches!(d.param_tys(id).first(), Some(Ty::Param(_)))
    {
        return None;
    }
    Some(view)
}
