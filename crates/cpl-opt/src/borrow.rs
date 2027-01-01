//! `borrow`: read a copied local in place when its source is stable for
//! the entire borrow (ownership-v2 design, p1.7.6 rule 3). Usually we prove
//! stability for the whole function. For a single temporary view we can
//! bound the borrow by the call that consumes it.
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;

pub(crate) fn borrow(f: &mut Func<CTy>, plain: &dyn Fn(&CTy) -> bool) {
    let mut tried = vec![false; f.locals.len()];
    while let Some((l, p, tail)) = next(&f.body, f, plain, &mut tried) {
        let mut body = f.body.clone();
        strip(&mut body, l);
        let root = p.local().expect("a copy candidate is rooted in a local");
        if writes(&body, l) || moves(&body, l) || addressed(&body, root) {
            continue;
        }
        if written(&body, root, &p) {
            let temporary = f.temps.get(l).copied().unwrap_or(true);
            if !temporary || !read_before_write(tail, l, |s| written(s, root, &p), plain) {
                continue;
            }
            // The binding and its drops are already stripped. A second use
            // anywhere, even on a different path, invalidates the proof.
            if super::local_uses(f.locals.len(), &f.params, &mut body)[l] != 1 {
                continue;
            }
        }
        visit_places(&mut body, &mut |q| {
            if q.local() == Some(l) {
                *q.root_mut() = p.clone();
            }
        });
        f.body = body;
    }
}

/// Exclude candidates whose address or loan can outlive a direct read.
pub(crate) fn unaddressed(f: &Func<CTy>, candidates: impl Iterator<Item = usize>) -> Vec<bool> {
    let mut available = vec![false; f.locals.len()];
    for l in candidates {
        available[l] = true;
    }
    any_expr(&f.body, &mut |e| {
        if let EK::AddrOf(p) | EK::Lent(p) = &e.kind {
            if let Some(l) = p.local() {
                available[l] = false;
            }
        }
        false
    });
    available
}

pub(crate) fn takes_view(value: &Expr<CTy>, slot: usize) -> bool {
    matches!(&value.kind, EK::Call(Target::Inst(_), args, _)
        if args.iter().any(|a| matches!(a, Arg::View(Place::Local(l)) if *l == slot)))
}

/// Lowering saves an earlier operand across a call in a later operand,
/// e.g. the container in `a[key(i)]`. A single view returning a plain
/// result ends the borrow. Writes after that call (including a loop's
/// next iteration) cannot affect it. Stay in the binding's basic block.
pub(crate) fn read_before_write(
    tail: &[Stmt<CTy>],
    temp: usize,
    writes_source: impl Fn(&[Stmt<CTy>]) -> bool,
    plain: &dyn Fn(&CTy) -> bool,
) -> bool {
    for stmt in tail {
        // A folded guard can leave a scalar operand assigned into a
        // local (e.g. the remainder used as an index).
        let (Stmt::Let(_, value)
        | Stmt::Assign(Place::Local(_), value)
        | Stmt::Return(Some(value))) = stmt
        else {
            return false;
        };
        if writes_source(std::slice::from_ref(stmt)) {
            return false;
        }
        if takes_view(value, temp) {
            return plain(&value.ty);
        }
        if matches!(stmt, Stmt::Return(_)) {
            return false;
        }
    }
    false
}

type Binding<'a> = (usize, Place<CTy>, &'a [Stmt<CTy>]);

/// The first local not yet tried that one `let` binds to a copy of another local's part.
fn next<'a>(
    b: &'a [Stmt<CTy>],
    f: &Func<CTy>,
    plain: &dyn Fn(&CTy) -> bool,
    tried: &mut [bool],
) -> Option<Binding<'a>> {
    let mut lets = vec![0usize; f.locals.len()];
    let mut found = Vec::new();
    collect(b, None, &mut lets, &mut found);
    let params: Vec<usize> = f.params.iter().map(|(l, _)| *l).collect();
    let pick = found.into_iter().find(|(l, p, _)| {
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
pub(crate) fn written(b: &[Stmt<CTy>], root: usize, p: &Place<CTy>) -> bool {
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

fn collect<'a>(
    b: &'a [Stmt<CTy>],
    item: Option<usize>,
    lets: &mut [usize],
    found: &mut Vec<Binding<'a>>,
) {
    for (i, s) in b.iter().enumerate() {
        match s {
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Let(l, e) => {
                lets[*l] += 1;
                // A callback owns its item until the turn ends. A read-only
                // unpack can use that owner directly even after last-use
                // marking turned the temporary's initializer into a move.
                let (EK::Copy(source) | EK::Move(source)) = &e.kind else {
                    continue;
                };
                if matches!(e.kind, EK::Move(_))
                    && !matches!(source, Place::Local(src) if Some(*src) == item)
                {
                    continue;
                }
                found.push((*l, source.clone(), &b[i + 1..]));
            }
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                collect(x, item, lets, found);
                collect(y, item, lets, found);
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| collect(a, item, lets, found)),
            Stmt::Region { var, body, .. } => collect(body, Some(*var), lets, found),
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
    rewrite_blocks(b, &mut |block| block.retain(keep));
}

/// Rewrite each block before visiting its remaining nested blocks.
pub(crate) fn rewrite_blocks(b: &mut Vec<Stmt<CTy>>, rewrite: &mut dyn FnMut(&mut Vec<Stmt<CTy>>)) {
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
pub(crate) fn any_in(e: &Expr<CTy>, is: &mut dyn FnMut(&Expr<CTy>) -> bool) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    #[test]
    fn a_single_view_must_finish_before_the_first_write() {
        let buf = CTy::Raw(Box::new(CTy::Int));
        let source = Place::Local(0);
        let saved = Stmt::Let(
            1,
            Expr {
                ty: buf.clone(),
                ..e(EK::Copy(source.clone()))
            },
        );
        let view = |l, ty| {
            let args = vec![Arg::View(Place::Local(l))];
            Stmt::Let(
                2,
                Expr {
                    ty,
                    ..e(EK::Call(Target::Inst(1), args, 0))
                },
            )
        };
        let read = |l| view(l, CTy::Bool);
        let lend = e(EK::Call(Target::Inst(2), vec![Arg::Lend(source)], 0));
        let write = Stmt::Expr(lend.clone());
        let optimize = |body| {
            let mut f = func(body);
            f.locals = vec![buf.clone(), buf.clone(), CTy::Bool];
            f.params = vec![(0, Mode::Mut)];
            borrow(&mut f, &|t| *t == CTy::Bool);
            f.body
        };
        assert_eq!(
            optimize(vec![saved.clone(), read(1), write.clone()]),
            [read(0), write.clone()]
        );
        let escaping = view(1, CTy::Lent(Box::new(buf.clone())));
        for body in [
            vec![saved.clone(), Stmt::Let(2, lend), read(1)],
            vec![saved.clone(), escaping, write.clone()],
            vec![saved.clone(), write.clone(), read(1)],
            vec![saved, read(1), write, read(1)],
        ] {
            assert_eq!(optimize(body.clone()), body);
        }
    }
}
