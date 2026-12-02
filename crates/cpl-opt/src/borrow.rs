//! `borrow`: a local of storage bound once to a copy of a part of a variable nothing writes,
//! and itself never written, moved or addressed, reads that part where it is: the copy and its
//! drop go (ownership-v2 design, p1.7.6 rule 3). `if let Some(s) = sep` on a read param is one.
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;

pub(crate) fn borrow(f: &mut Func<CTy>, plain: &dyn Fn(&CTy) -> bool) {
    let mut tried = vec![false; f.locals.len()];
    while let Some((l, p)) = next(&f.body, f, plain, &mut tried) {
        let mut body = f.body.clone();
        strip(&mut body, l);
        let root = p.local().unwrap_or(l);
        let kept = [sets(&body, l), addressed(&body, l), moves(&body, l)];
        if kept.contains(&true) || sets(&body, root) || addressed(&body, root) {
            continue;
        }
        visit_places(&mut body, &mut |q| {
            if q.local() == Some(l) {
                *q.root_mut() = p.clone();
            }
        });
        f.body = body;
    }
}

/// The first local not yet tried that one `let` binds to a copy of another local's part.
fn next(
    b: &[Stmt<CTy>],
    f: &Func<CTy>,
    plain: &dyn Fn(&CTy) -> bool,
    tried: &mut [bool],
) -> Option<(usize, Place<CTy>)> {
    let mut lets = vec![0usize; f.locals.len()];
    let mut found = Vec::new();
    collect(b, &mut lets, &mut found);
    let params: Vec<usize> = f.params.iter().map(|(l, _)| *l).collect();
    let pick = found.into_iter().find(|(l, p)| {
        !tried[*l]
            && lets[*l] == 1
            && !params.contains(l)
            && !plain(&f.locals[*l])
            && parts(p)
            && p.local().is_some_and(|r| r != *l)
    })?;
    tried[pick.0] = true;
    Some(pick)
}

/// A local with fields and variants over it, nothing a write elsewhere could reach.
fn parts(p: &Place<CTy>) -> bool {
    match p {
        Place::Local(_) => true,
        Place::Field(b, _) | Place::Variant(b, _) => parts(b),
        Place::Global(_)
        | Place::Named(_)
        | Place::Deref(_)
        | Place::Slot(..)
        | Place::Through(_) => false,
    }
}

fn collect(b: &[Stmt<CTy>], lets: &mut [usize], found: &mut Vec<(usize, Place<CTy>)>) {
    for s in b {
        match s {
            Stmt::Let(l, e) => {
                lets[*l] += 1;
                if let EK::Copy(p) = &e.kind {
                    found.push((*l, p.clone()));
                }
            }
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                collect(x, lets, found);
                collect(y, lets, found);
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| collect(a, lets, found)),
            Stmt::Region { body, .. } => collect(body, lets, found),
            Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Yield(_)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Fact(_) => {}
        }
    }
}

/// `b` without local `l`'s `let`s and drops.
fn strip(b: &mut Vec<Stmt<CTy>>, l: usize) {
    retain(b, &|s| {
        !matches!(s, Stmt::Let(x, _) if *x == l)
            && !matches!(s, Stmt::Drop(p) if p.local() == Some(l))
    });
}

/// `b` with only the statements `keep` keeps, at every depth.
pub(crate) fn retain(b: &mut Vec<Stmt<CTy>>, keep: &dyn Fn(&Stmt<CTy>) -> bool) {
    b.retain(keep);
    for s in b {
        match s {
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                retain(x, keep);
                retain(y, keep);
            }
            Stmt::Switch(_, arms) => arms.iter_mut().for_each(|a| retain(a, keep)),
            Stmt::Region { body, .. } => retain(body, keep),
            Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Yield(_)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Fact(_) => {}
        }
    }
}

/// Whether `b` moves local `l` or a part of it.
fn moves(b: &[Stmt<CTy>], l: usize) -> bool {
    any_expr(
        b,
        &|e| matches!(&e.kind, EK::Move(p) if p.local() == Some(l)),
    )
}

/// Whether `is` holds of an expression of `b`, at any depth.
pub(crate) fn any_expr(b: &[Stmt<CTy>], is: &dyn Fn(&Expr<CTy>) -> bool) -> bool {
    let e = |e: &Expr<CTy>| any_in(e, is);
    b.iter().any(|s| match s {
        Stmt::Let(_, x) | Stmt::Assign(_, x) | Stmt::Expr(x) | Stmt::Yield(x) | Stmt::Fact(x) => {
            e(x)
        }
        Stmt::Return(x) => x.as_ref().is_some_and(e),
        Stmt::If(c, x, y) => e(c) || any_expr(x, is) || any_expr(y, is),
        Stmt::Loop(x, y, _) => any_expr(x, is) || any_expr(y, is),
        Stmt::Switch(c, arms) => e(c) || arms.iter().any(|a| any_expr(a, is)),
        Stmt::Check { cond, .. } => e(cond),
        Stmt::Event(EventPoint { vals, .. }) => vals.iter().any(e),
        Stmt::Region { args, body, .. } => any_arg(args, is) || any_expr(body, is),
        Stmt::LendOut(_) | Stmt::Drop(_) | Stmt::Break | Stmt::Continue => false,
    })
}
fn any_in(e: &Expr<CTy>, is: &dyn Fn(&Expr<CTy>) -> bool) -> bool {
    is(e)
        || match &e.kind {
            EK::Intr(_, xs, _) | EK::Call(_, xs, _) => any_arg(xs, is),
            EK::CallValue(f, xs, _) => any_in(f, is) || any_arg(xs, is),
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().any(|x| any_in(x, is)),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => any_in(x, is),
            EK::Int(_) | EK::TypeValue(_) | EK::F64(_) | EK::Bool(_) | EK::Unit | EK::Copy(_) => {
                false
            }
            EK::Move(_) | EK::Pass(..) | EK::AddrOf(_) | EK::Lent(_) | EK::Text(_) => false,
            EK::Tag(_) | EK::DomLen(_) | EK::DomLo(_) | EK::DomHeld(_) | EK::DomCounted(_) => false,
            EK::HasBound(..) => false,
        }
}
fn any_arg(xs: &[Arg<CTy>], is: &dyn Fn(&Expr<CTy>) -> bool) -> bool {
    xs.iter()
        .any(|a| matches!(a, Arg::Value(v) if any_in(v, is)))
}
