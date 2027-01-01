//! `borrow`: a local of storage bound once to a copy of a part of a variable nothing writes,
//! and itself never written, moved or addressed, where nothing writes a part of that variable
//! that may overlap it, reads that part where it is: the copy and its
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
        if kept.contains(&true) || written(&body, root, &p) || addressed(&body, root) {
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

/// Whether `b` binds local `root` or writes, moves, drops or lends out a part of it that may
/// overlap `p`.
fn written(b: &[Stmt<CTy>], root: usize, p: &Place<CTy>) -> bool {
    let hit = |q: &Place<CTy>| q.local() == Some(root) && !apart(q, p);
    let lends = |xs: &[Arg<CTy>]| xs.iter().any(|a| matches!(a, Arg::Lend(q) if hit(q)));
    any_stmt(b, &mut |s| {
        matches!(s, Stmt::Let(x, _) if *x == root)
            || matches!(s, Stmt::Assign(q, _) | Stmt::LendOut(q) | Stmt::Drop(q) if hit(q))
            || matches!(s, Stmt::Region { args, .. } if lends(args))
    }) || any_expr(b, &mut |e| {
        matches!(&e.kind, EK::Move(q) | EK::AddrOf(q) if hit(q))
            || matches!(&e.kind, EK::Call(_, xs, _) | EK::Intr(_, xs, _) | EK::CallValue(_, xs, _) if lends(xs))
    })
}

/// Whether two places of one variable part at a field, so neither holds the other.
fn apart(q: &Place<CTy>, p: &Place<CTy>) -> bool {
    let (q, p) = (path(q), path(p));
    let common = q.iter().zip(&p).find(|(a, b)| a != b);
    matches!(common, Some((Some((true, a)), Some((true, b)))) if a != b)
}

/// A place's steps from its variable out: a field `(true, i)`, a variant `(false, i)`, or
/// another step.
fn path(p: &Place<CTy>) -> Vec<Option<(bool, usize)>> {
    let (b, step) = match p {
        Place::Walked(gen, ..) => match *gen {},
        Place::Local(_) | Place::Global(_) | Place::Named(_) => return Vec::new(),
        Place::Field(b, i) => (b, Some((true, *i))),
        Place::Variant(b, i) => (b, Some((false, *i))),
        Place::Deref(b) | Place::Slot(b, _) | Place::Through(b) => (b, None),
    };
    let mut v = path(b);
    v.push(step);
    v
}

/// Whether `is` holds of a statement of `b`, at any depth.
pub(crate) fn any_stmt(b: &[Stmt<CTy>], is: &mut impl FnMut(&Stmt<CTy>) -> bool) -> bool {
    b.iter().any(|s| {
        is(s)
            || match s {
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => any_stmt(x, is) || any_stmt(y, is),
                Stmt::Switch(_, arms) => arms.iter().any(|a| any_stmt(a, is)),
                Stmt::Region { body, .. } => any_stmt(body, is),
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
                | Stmt::Fact(_) => false,
            }
    })
}

/// A local with fields and variants over it, nothing a write elsewhere could reach.
fn parts(p: &Place<CTy>) -> bool {
    match p {
        Place::Walked(gen, ..) => match *gen {},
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
            Stmt::Walk { gen, .. } => match *gen {},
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
    rewrite_blocks(b, &|block| block.retain(keep));
}

/// Rewrite each block before visiting its remaining nested blocks.
pub(crate) fn rewrite_blocks(b: &mut Vec<Stmt<CTy>>, rewrite: &dyn Fn(&mut Vec<Stmt<CTy>>)) {
    rewrite(b);
    for s in b {
        match s {
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                rewrite_blocks(x, rewrite);
                rewrite_blocks(y, rewrite);
            }
            Stmt::Switch(_, arms) => arms.iter_mut().for_each(|a| rewrite_blocks(a, rewrite)),
            Stmt::Region { body, .. } => rewrite_blocks(body, rewrite),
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
        &mut |e| matches!(&e.kind, EK::Move(p) if p.local() == Some(l)),
    )
}

/// Whether `is` holds of an expression of `b`, at any depth.
pub(crate) fn any_expr(b: &[Stmt<CTy>], is: &mut dyn FnMut(&Expr<CTy>) -> bool) -> bool {
    b.iter().any(|s| match s {
        Stmt::Walk { gen, .. } => match *gen {},
        Stmt::Let(_, x) | Stmt::Assign(_, x) | Stmt::Expr(x) | Stmt::Yield(x) | Stmt::Fact(x) => {
            any_in(x, is)
        }
        Stmt::Return(x) => x.as_ref().is_some_and(|e| any_in(e, is)),
        Stmt::If(c, x, y) => any_in(c, is) || any_expr(x, is) || any_expr(y, is),
        Stmt::Loop(x, y, _) => any_expr(x, is) || any_expr(y, is),
        Stmt::Switch(c, arms) => any_in(c, is) || arms.iter().any(|a| any_expr(a, is)),
        Stmt::Check { cond, .. } => any_in(cond, is),
        Stmt::Event(EventPoint { vals, .. }) => vals.iter().any(|e| any_in(e, is)),
        Stmt::Region { args, body, .. } => any_arg(args, is) || any_expr(body, is),
        Stmt::LendOut(_) | Stmt::Drop(_) | Stmt::Break | Stmt::Continue => false,
    })
}
fn any_in(e: &Expr<CTy>, is: &mut dyn FnMut(&Expr<CTy>) -> bool) -> bool {
    is(e)
        || match &e.kind {
            EK::WalkBuild { gen, .. } => match *gen {},
            EK::Kept(gen, ..) => match *gen {},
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
fn any_arg(xs: &[Arg<CTy>], is: &mut dyn FnMut(&Expr<CTy>) -> bool) -> bool {
    xs.iter()
        .any(|a| matches!(a, Arg::Value(v) if any_in(v, is)))
}
