//! A walk can build the same collection on every turn. Keep the first
//! evaluation at its original site (the walk might be empty or the call
//! might trap), and reuse the result only for an exclusive read.
use super::*;
use cpl_ty::intr::Intr;

/// All state comes from arguments and immutable scalar globals. Helpers
/// may update their arguments: at the root we pass only scalar values.
/// Exclude indirect accesses, suspended calls and input observations.
pub(super) fn closed(f: &mut Func<CTy>, safe: &[bool], p: &Program) -> bool {
    if f.fast.is_some() || f.region.is_some() {
        return false;
    }
    let mut confined = true;
    visit_places(&mut f.body, &mut |q| {
        confined &= match storage::field_base(q) {
            Place::Local(_) => true,
            Place::Global(g) => {
                p.global_rows.get(*g).is_some_and(GlobalRow::fixed) && scalar(&p.globals[*g])
            }
            Place::Named(_)
            | Place::Field(..)
            | Place::Variant(..)
            | Place::Deref(_)
            | Place::Slot(..)
            | Place::Through(_)
            | Place::Walked(..) => false,
        };
    });
    confined
        && !borrow::any_stmt(&f.body, &mut |s| {
            matches!(
                s,
                Stmt::Region { .. } | Stmt::Yield(_) | Stmt::LendOut(_) | Stmt::Event(_)
            )
        })
        && !borrow::any_expr(&f.body, &mut |e| match &e.kind {
            EK::Call(Target::Inst(i), ..) => !safe[*i],
            EK::Call(..) | EK::CallValue(..) | EK::AddrOf(_) | EK::Pass(..) | EK::Lent(_) => true,
            EK::Intr(op, ..) => {
                *op == Intr::InputLeft
                    || (op.effectful() && !matches!(op, Intr::RawSet | Intr::RawTake))
            }
            EK::DomLen(_) | EK::DomLo(_) | EK::DomHeld(_) | EK::DomCounted(_) => true,
            EK::WalkBuild { gen, .. } => match *gen {},
            EK::Kept(gen, ..) => match *gen {},
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Unit
            | EK::Copy(_)
            | EK::Move(_)
            | EK::Text(_)
            | EK::MakeStruct(_)
            | EK::MakeClosure(_)
            | EK::Inject(_)
            | EK::Widen(_)
            | EK::MakeUnion(..)
            | EK::Tag(_)
            | EK::HasBound(..) => false,
        })
}

pub(super) fn builders(
    fs: &mut [Func<CTy>],
    p: &Program,
    order: &[usize],
    stack: &Stack,
) -> Vec<bool> {
    let mut safe = vec![false; fs.len()];
    for &i in order {
        safe[i] = !stack.checked(i) && closed(&mut fs[i], &safe, p);
    }
    for (ok, f) in safe.iter_mut().zip(fs) {
        *ok = *ok
            && p.stores(&f.ret)
            && f.params
                .iter()
                .all(|&(l, mode)| mode == Mode::Read && scalar(&f.locals[l]));
    }
    safe
}

/// One view of the whole result, with no other access except initialization
/// and cleanup. Test the enclosing generator too: it can update a lent
/// argument between turns even if the consumer never writes it.
fn candidate(
    stmt: &Stmt<CTy>,
    builders: &[bool],
    private: &[bool],
    uses: &[usize],
    locals: &[CTy],
    p: &Program,
) -> bool {
    let Stmt::Region {
        lend: false, body, ..
    } = stmt
    else {
        return false;
    };
    let [Stmt::Drop(Place::Local(old)), Stmt::Let(slot, call), walk, ..] = body.as_slice() else {
        return false;
    };
    let EK::Call(Target::Inst(i), args, _) = &call.kind else {
        return false;
    };
    builders[*i]
        && old == slot
        && private[*slot]
        && uses[*slot] == 3
        && storage::walk_views(walk, *slot, locals, &|t| p.plain(t)) == 1
        && args.iter().all(|arg| {
            let Arg::Value(value) = arg else { return false };
            if let EK::Copy(q @ Place::Local(l)) = &value.kind {
                private[*l] && !borrow::written(std::slice::from_ref(stmt), *l, q)
            } else {
                values::literal(value).is_some()
            }
        })
}

pub(super) fn reuse(f: &mut Func<CTy>, builders: &[bool], p: &Program) -> usize {
    if !borrow::any_expr(
        &f.body,
        &mut |e| matches!(e.kind, EK::Call(Target::Inst(i), ..) if builders[i]),
    ) {
        return 0;
    }
    // Each initialized region adds one first-turn flag.
    let before = f.locals.len();
    let private = copies::private_locals(f);
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        let mut out = Vec::with_capacity(block.len());
        for mut stmt in block.drain(..) {
            if candidate(&stmt, builders, &private, &uses, &f.locals, p) {
                initialize(&mut stmt, &mut f.locals, &f.drops, &mut out);
            }
            out.push(stmt);
        }
        *block = out;
    });
    f.locals.len() - before
}

/// Release the previous walk's value before resetting the slot. The
/// empty value owns nothing, so normal function cleanup also handles
/// zero turns, early returns and traps. Only the first turn fills it.
fn initialize(
    stmt: &mut Stmt<CTy>,
    locals: &mut Vec<CTy>,
    drops: &[usize],
    before: &mut Vec<Stmt<CTy>>,
) {
    let Stmt::Region { body, .. } = stmt else {
        return;
    };
    let Stmt::Let(slot, call) = &body[1] else {
        return;
    };
    if !drops.contains(slot) {
        return;
    }
    let site = call.site;
    let flag = |kind| Expr {
        kind,
        ty: CTy::Bool,
        site,
    };
    let first = locals.len();
    locals.push(CTy::Bool);
    let empty = Expr {
        kind: EK::Intr(Intr::Unset, vec![], site),
        ty: call.ty.clone(),
        site,
    };
    let slot = *slot;
    before.push(body.remove(0));
    before.push(Stmt::Let(slot, empty));
    before.push(Stmt::Let(first, flag(EK::Bool(true))));
    let init = vec![
        body.remove(0),
        Stmt::Assign(Place::Local(first), flag(EK::Bool(false))),
    ];
    body.insert(
        0,
        Stmt::If(flag(EK::Copy(Place::Local(first))), init, vec![]),
    );
}
