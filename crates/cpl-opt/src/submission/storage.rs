//! The C++ frame starts with empty storage, and moving out of an owned
//! local empties it. Other engines can keep a holder until the next drop.
use super::*;

pub(super) fn simplify(f: &mut Func<CTy>) {
    let mut owned = vec![false; f.locals.len()];
    for &l in &f.drops {
        owned[l] = true;
    }
    // A non-parameter slot cannot hold anything before its first mention.
    // Only remove drops in the outer block, which runs at most once. A
    // nested statement counts as touching every local in all its paths.
    let mut fresh = owned.clone();
    for &(l, _) in &f.params {
        fresh[l] = false;
    }
    f.body.retain_mut(|s| {
        if matches!(s, Stmt::Drop(Place::Local(l)) if fresh[*l]) {
            return false;
        }
        visit_places(std::slice::from_mut(s), &mut |p| {
            if let Some(l) = p.local() {
                fresh[l] = false;
            }
        });
        true
    });

    // Without the empty drops a temporary often goes straight into the
    // next binding or return. Both ends own their values, so evaluation,
    // including any clone or trap, stays exactly where it was.
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    let mut out = Vec::with_capacity(f.body.len());
    for mut stmt in f.body.drain(..) {
        if let (Some(Stmt::Let(t, value)), Some(dest)) =
            (out.last_mut(), receiver(&mut stmt, &owned))
        {
            if owned[*t]
                && uses[*t] == 2
                && value.ty == f.locals[*t]
                && value.ty == dest.ty
                && dest.kind == EK::Move(Place::Local(*t))
            {
                std::mem::swap(value, dest);
                out.pop();
            }
        }
        out.push(stmt);
    }
    f.body = out;
}

fn receiver<'a>(s: &'a mut Stmt<CTy>, owned: &[bool]) -> Option<&'a mut Expr<CTy>> {
    if let Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e) = s {
        return owned[*l].then_some(e);
    }
    if let Stmt::Return(e) = s {
        return e.as_mut();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    fn raw(kind: EK<CTy>) -> Expr<CTy> {
        Expr {
            ty: CTy::Raw(Box::new(CTy::Int)),
            ..e(kind)
        }
    }

    #[test]
    fn a_fresh_owner_can_receive_the_result_directly() {
        let call = raw(EK::Call(Target::Inst(1), vec![], 0));
        let mut f = func(vec![
            Stmt::Drop(Place::Local(0)),
            Stmt::Let(0, call.clone()),
            Stmt::Drop(Place::Local(1)),
            Stmt::Let(1, raw(EK::Move(Place::Local(0)))),
            Stmt::Return(Some(raw(EK::Move(Place::Local(1))))),
        ]);
        f.locals = vec![call.ty.clone(); 2];
        f.ret = call.ty.clone();
        f.drops = vec![0, 1];
        simplify(&mut f);
        assert_eq!(f.body, [Stmt::Return(Some(call))]);
    }

    #[test]
    fn keep_storage_across_a_branch_borrow_or_possible_trap() {
        let place = Place::Local(0);
        let produce = Stmt::Let(0, raw(EK::Call(Target::Inst(1), vec![], 0)));
        let take = Stmt::Let(1, raw(EK::Move(place.clone())));
        let mut f = func(vec![
            Stmt::If(e(EK::Bool(true)), vec![produce.clone()], vec![]),
            Stmt::Drop(place.clone()),
            produce,
            Stmt::Expr(e(EK::Call(
                Target::Inst(2),
                vec![Arg::View(place.clone())],
                0,
            ))),
            take,
            Stmt::Return(Some(raw(EK::Copy(Place::Local(1))))),
        ]);
        f.locals = vec![CTy::Raw(Box::new(CTy::Int)); 2];
        f.drops = vec![0, 1];
        let original = f.clone();
        simplify(&mut f);
        assert_eq!(f, original);
    }

    #[test]
    fn params_repeated_writes_and_loop_carried_values_keep_their_drops() {
        let write = Stmt::Let(1, raw(EK::Copy(Place::Local(0))));
        let mut f = func(vec![
            write.clone(),
            Stmt::Drop(Place::Local(1)),
            write,
            Stmt::Loop(
                vec![
                    Stmt::Drop(Place::Local(2)),
                    Stmt::Let(2, raw(EK::Copy(Place::Local(1)))),
                ],
                vec![],
                0,
            ),
            Stmt::Drop(Place::Local(2)),
            Stmt::Drop(Place::Local(3)),
        ]);
        f.locals = vec![CTy::Raw(Box::new(CTy::Int)); 4];
        f.params = vec![(0, Mode::Read), (3, Mode::Own)];
        f.drops = vec![1, 2, 3];
        let original = f.clone();
        simplify(&mut f);
        assert_eq!(f, original);
    }
}
