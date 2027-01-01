//! The C++ frame starts with empty storage, and moving out of an owned
//! local empties it. Other engines can keep a holder until the next drop.
use super::*;

/// Summarize callees before rewriting any caller. Both reader and builder
/// proofs depend on the same reachable call graph.
pub(super) struct Analysis {
    headers: BTreeMap<usize, headers::Header>,
    readers: Vec<bool>,
    builders: Vec<bool>,
}

impl Analysis {
    pub(super) fn new(fs: &mut [Func<CTy>], p: &Program, stack: &Stack) -> Self {
        let order = cpl_ir::run::CallOrder::new(p, fs).postorder;
        Self {
            headers: headers::constructors(fs, p, stack),
            readers: readers::analyze(fs, p, &order),
            builders: invariant::builders(fs, p, &order, stack),
        }
    }

    pub(super) fn apply(&self, f: &mut Func<CTy>, p: &Program) {
        headers::simplify(f, &self.headers, &self.readers, &p.global_rows, &|t| {
            p.plain(t)
        });
        simplify(f);
        snapshots::simplify(f, &self.readers, p);
        invariant::reuse(f, &self.builders, p);
    }
}

/// Peel only record fields. A pointer, index or variant would need
/// a separate proof that the selected storage stays valid.
pub(super) fn field_base(mut place: &Place) -> &Place {
    while let Place::Field(base, _) = place {
        place = base;
    }
    place
}

/// A callback cannot replace a fixed global. Local owners also need a
/// write check over the lifetime of the loan. Indirect bases are unknown.
pub(super) fn stable_base<'a>(
    place: &'a Place,
    available: &[bool],
    globals: &[GlobalRow],
) -> Option<&'a Place> {
    let base = field_base(place);
    let stable = matches!(base, Place::Local(l) if available[*l])
        || matches!(base, Place::Global(g) if globals.get(*g).is_some_and(GlobalRow::fixed));
    stable.then_some(base)
}

/// A walk consumes these views by the end of the region. Plain items
/// cannot carry storage out. The caller must check the entire region
/// (including the loop body) for writes to the backing owner.
pub(super) fn walk_views(
    stmt: &Stmt<CTy>,
    slot: usize,
    locals: &[CTy],
    plain: &dyn Fn(&CTy) -> bool,
) -> usize {
    let Stmt::Region {
        var,
        args,
        lend: false,
        ..
    } = stmt
    else {
        return 0;
    };
    if !plain(&locals[*var]) {
        return 0;
    }
    args.iter()
        .filter(|arg| matches!(arg, Arg::View(Place::Local(l)) if *l == slot))
        .count()
}

/// Count each definition and use across all paths. Whole-slot drops
/// disappear with ownership, but projected drops still require it.
pub(super) fn uses(f: &mut Func<CTy>) -> Vec<usize> {
    let mut uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    borrow::any_stmt(&f.body, &mut |s| {
        if let Stmt::Drop(Place::Local(l)) = s {
            uses[*l] -= 1;
        }
        false
    });
    uses
}

/// Borrowed bindings copy the owner's bits. Neither an overwrite nor
/// frame cleanup may release the buffers they point to.
pub(super) fn mark_lent(f: &mut Func<CTy>, lent: &BTreeSet<usize>) {
    if lent.is_empty() {
        return;
    }
    f.lent.resize(f.locals.len(), false);
    for &l in lent {
        f.lent[l] = true;
    }
    f.drops.retain(|l| !lent.contains(l));
    borrow::retain(
        &mut f.body,
        &|s| !matches!(s, Stmt::Drop(Place::Local(l)) if lent.contains(l)),
    );
}

fn simplify(f: &mut Func<CTy>) {
    let mut owned = vec![false; f.locals.len()];
    for &l in &f.drops {
        owned[l] = true;
    }
    let mut fresh = owned.clone();
    for &(l, _) in &f.params {
        fresh[l] = false;
    }
    remove_empty_drops(&mut f.body, &mut fresh);
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    let mut body = std::mem::take(&mut f.body);
    borrow::rewrite_blocks(&mut body, &mut |block| {
        forward_moves(block, f, &owned, &uses);
    });
    f.body = body;
    move_returned_fields(f, &owned);
}

/// A non-parameter slot cannot hold anything before its first mention.
/// Visit branches in order, conservatively counting all earlier arms as
/// possible uses. A loop or callback can run repeatedly, so keep its
/// drops and count every local it mentions as used.
fn remove_empty_drops(block: &mut Vec<Stmt<CTy>>, fresh: &mut [bool]) {
    block.retain_mut(|s| {
        if matches!(s, Stmt::Drop(Place::Local(l)) if fresh[*l]) {
            return false;
        }
        let mut touch = |p: &mut Place| {
            if let Some(l) = p.local() {
                fresh[l] = false;
            }
        };
        if let Stmt::If(test, yes, no) = s {
            visit_places(&mut [Stmt::Expr(test.clone())], &mut touch);
            remove_empty_drops(yes, fresh);
            remove_empty_drops(no, fresh);
        } else if let Stmt::Switch(test, arms) = s {
            visit_places(&mut [Stmt::Expr(test.clone())], &mut touch);
            for arm in arms {
                remove_empty_drops(arm, fresh);
            }
        } else {
            visit_places(std::slice::from_mut(s), &mut touch);
        }
        true
    });
}

fn forward_moves(block: &mut Vec<Stmt<CTy>>, f: &Func<CTy>, owned: &[bool], uses: &[usize]) {
    // Without the empty drops a temporary often goes straight into the
    // next binding or return. The frame releases an ordinary owner. An
    // overwrite temporary has its own Drop immediately after the move
    // instead. In C++ that slot is already empty. Never cross a release
    // of the destination or move evaluation past another statement.
    let mut out = Vec::with_capacity(block.len());
    let mut input = std::mem::take(block).into_iter().peekable();
    while let Some(mut stmt) = input.next() {
        if let (Some(Stmt::Let(t, value)), Some(dest)) =
            (out.last_mut(), receiver(&mut stmt, owned))
        {
            let released =
                matches!(input.peek(), Some(Stmt::Drop(Place::Local(slot))) if slot == t);
            if (owned[*t] || released)
                && uses[*t] == 2 + usize::from(released)
                && !f.is_lent(*t)
                && value.ty == f.locals[*t]
                && value.ty == dest.ty
                && dest.kind == EK::Move(Place::Local(*t))
            {
                std::mem::swap(value, dest);
                out.pop();
                if released {
                    input.next();
                }
            }
        }
        out.push(stmt);
    }
    *block = out;
}

/// Repacking an owned record at the end of a function can transfer its
/// buffers directly. Apart from disjoint fields, allow only literals and
/// scalar locals. A read through a borrow could observe an emptied field.
/// The frame still releases every field left behind.
fn move_returned_fields(f: &mut Func<CTy>, owned: &[bool]) {
    let Some(Stmt::Return(Some(Expr {
        kind: EK::MakeStruct(fields),
        ..
    }))) = f.body.last_mut()
    else {
        return;
    };
    let mut seen = BTreeSet::new();
    for field in fields.iter() {
        if scalar(&field.ty)
            && matches!(
                field.kind,
                EK::Int(_) | EK::Bool(_) | EK::Copy(Place::Local(_))
            )
        {
            continue;
        }
        let EK::Copy(Place::Field(base, index)) = &field.kind else {
            return;
        };
        let Place::Local(local) = **base else {
            return;
        };
        if !owned[local] || !seen.insert((local, *index)) {
            return;
        }
    }
    for field in fields {
        if let EK::Copy(place @ Place::Field(..)) = &field.kind {
            field.kind = EK::Move(place.clone());
        }
    }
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
    fn repacking_transfers_only_distinct_owned_fields() {
        let field = |i| Place::Field(Box::new(Place::Local(0)), i);
        let pack = |parts| Stmt::Return(Some(e(EK::MakeStruct(parts))));
        let first = raw(EK::Copy(field(0)));
        let second = raw(EK::Copy(field(1)));
        let distinct = pack(vec![first.clone(), second]);
        let mut f = func(vec![distinct.clone()]);
        simplify(&mut f);
        assert_eq!(f.body, [distinct]);

        f.drops = vec![0];
        simplify(&mut f);
        assert_eq!(
            f.body,
            [pack(vec![raw(EK::Move(field(0))), raw(EK::Move(field(1)))])]
        );

        let repeated = pack(vec![first.clone(), first]);
        f.body = vec![repeated.clone()];
        simplify(&mut f);
        assert_eq!(f.body, [repeated]);
    }

    #[test]
    fn an_overwrite_can_skip_its_staging_slot_only_after_the_old_drop_is_gone() {
        let call = raw(EK::Call(Target::Inst(1), vec![], 0));
        let stage = Stmt::Let(1, call.clone());
        let drop_old = Stmt::Drop(Place::Local(0));
        let take = Stmt::Assign(Place::Local(0), raw(EK::Move(Place::Local(1))));
        let release = Stmt::Drop(Place::Local(1));
        let mut f = func(vec![stage, drop_old, take, release]);
        f.locals = vec![call.ty.clone(); 2];
        f.drops = vec![0];
        f.params = vec![(0, Mode::Own)];
        let original = f.body.clone();
        simplify(&mut f);
        assert_eq!(f.body, original);

        f.params.clear();
        simplify(&mut f);
        assert_eq!(f.body, [Stmt::Assign(Place::Local(0), call)]);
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
    fn a_branch_can_return_a_fresh_owner_but_must_release_a_previous_value() {
        let call = raw(EK::Call(Target::Inst(1), vec![], 0));
        let produce = Stmt::Let(0, call.clone());
        let drop = Stmt::Drop(Place::Local(0));
        let take = Stmt::Return(Some(raw(EK::Move(Place::Local(0)))));
        let test = e(EK::Bool(true));
        let branch = Stmt::If(
            test.clone(),
            vec![drop.clone(), produce.clone(), take],
            vec![],
        );
        let mut f = func(vec![branch.clone()]);
        f.locals = vec![call.ty.clone()];
        f.ret = call.ty.clone();
        f.drops = vec![0];
        simplify(&mut f);
        assert_eq!(
            f.body,
            [Stmt::If(test, vec![Stmt::Return(Some(call))], vec![])]
        );

        f.body = vec![produce, branch];
        let before = f.body.clone();
        simplify(&mut f);
        assert_eq!(f.body, before);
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
