//! A fixed global or a localized owner can back an indexed result after
//! ownership has materialized a snapshot. Borrow through the last read,
//! including any intermediate slots used to stage the receiver.
use super::*;

struct Types<'a> {
    plain: &'a dyn Fn(&CTy) -> bool,
    parts: &'a dyn Fn(&CTy) -> Vec<CTy>,
}

impl Types<'_> {
    // A direct call returns owned buffers by value. A result containing
    // an address could instead keep a view of the argument alive. Stop
    // at raw storage so recursive types cannot cause an unbounded walk.
    fn independent(&self, ty: &CTy) -> bool {
        if !matches!(ty, CTy::Struct(..)) {
            return self.independent_leaf(ty);
        }
        cpl_ty::walk::fold(
            ty,
            false,
            |_| (0, 0),
            |_, _| false,
            |t, visit| {
                if matches!(t, CTy::Struct(..)) {
                    (self.parts)(t).iter().all(visit)
                } else {
                    self.independent_leaf(t)
                }
            },
        )
    }

    fn independent_leaf(&self, ty: &CTy) -> bool {
        if let CTy::Raw(cell) = ty {
            (self.plain)(cell)
        } else {
            (self.plain)(ty)
        }
    }
}

/// A lending call with one possible source. The owner may change on
/// the next loop turn, but must have no outstanding address or loan.
fn source<'a>(
    e: &'a Expr<CTy>,
    available: &[bool],
    globals: &[GlobalRow],
    plain: &dyn Fn(&CTy) -> bool,
) -> Option<&'a Place> {
    let (CTy::Lent(_), EK::Call(Target::Inst(_), args, _)) = (&e.ty, &e.kind) else {
        return None;
    };
    let mut owner = None;
    for arg in args {
        match arg {
            Arg::View(place) if owner.is_none() => {
                owner = Some(storage::stable_base(place, available, globals)?);
            }
            // A plain key (including a tuple of indices) cannot supply the loan.
            Arg::Value(v) if plain(&v.ty) => {}
            Arg::View(_) | Arg::Value(_) | Arg::Lend(_) => return None,
        }
    }
    owner
}

/// A reader can neither replace its caller's storage nor return a loan.
/// Internal helpers can return views. Only the final result must be plain.
/// Unresolved calls and back edges have no proof and keep their snapshots.
pub(super) fn readers(fs: &[Func<CTy>], p: &Program) -> Vec<bool> {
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

// Even for mutable globals, a snapshot can borrow until the next
// statement if its entire use is one read with a storage-free result.
fn immediate_read(stmt: &mut Stmt<CTy>, slot: usize, readers: &[bool]) -> bool {
    let Some(e) = operands::consumer(stmt) else {
        return false;
    };
    if let EK::Move(p) = &e.kind {
        if scalar(&e.ty) && *storage::field_base(p) == Place::Local(slot) {
            e.kind = EK::Copy(p.clone());
            return true;
        }
    }
    if let EK::Call(Target::Inst(i), args, _) = &e.kind {
        return readers[*i]
            && args.iter().all(read_arg)
            && args
                .iter()
                .any(|a| matches!(a, Arg::View(p) if p.local() == Some(slot)));
    }
    operands::read(e, operands::MAX_DEPTH)
        && borrow::any_in(
            e,
            &mut |v| matches!(&v.kind, EK::Copy(p) if p.local() == Some(slot)),
        )
}

pub(super) fn simplify(f: &mut Func<CTy>, readers: &[bool], p: &Program) {
    let types = Types {
        plain: &|t| p.plain(t),
        parts: &|t| p.parts(t),
    };
    borrow(f, readers, &p.global_rows, &types);
}

fn borrow(f: &mut Func<CTy>, readers: &[bool], globals: &[GlobalRow], types: &Types<'_>) {
    if !f.locals.iter().any(|t| matches!(t, CTy::Lent(_))) {
        return;
    }
    // A mutable parameter has exclusive access for the call. Like a local
    // owner it can change between reads, so check each loan for writes.
    let exclusive = f
        .params
        .iter()
        .filter_map(|&(l, mode)| (mode == Mode::Mut).then_some(l));
    let mut available = borrow::unaddressed(f, f.drops.iter().copied().chain(exclusive));
    // A lender's binding can name someone else's storage.
    borrow::any_stmt(&f.body, &mut |s| {
        if let Stmt::Region { var, .. } = s {
            available[*var] = false;
        }
        false
    });
    let uses = storage::uses(f);
    let mut lent = BTreeSet::new();
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        let mut tail = block.as_mut_slice();
        while let Some((stmt, rest)) = tail.split_first_mut() {
            tail = rest;
            if let Some((slot, EK::Copy(Place::Through(_)))) = binding(stmt) {
                if !(types.plain)(&f.locals[slot])
                    && uses[slot] == 2
                    && tail
                        .first_mut()
                        .is_some_and(|s| immediate_read(s, slot, readers))
                {
                    lent.insert(slot);
                }
                continue;
            }
            let Stmt::Let(pointer, call) = stmt else {
                continue;
            };
            let Some(owner) = source(call, &available, globals, types.plain) else {
                continue;
            };
            if uses[*pointer] == 2 {
                forward(*pointer, owner, tail, &uses, &f.locals, types, &mut lent);
            }
        }
    });
    storage::mark_lent(f, &lent);
}

fn binding(s: &Stmt<CTy>) -> Option<(usize, &EK<CTy>)> {
    if let Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e) = s {
        return Some((*l, &e.kind));
    }
    None
}

/// Accept a single dereference followed by single-use moves. Commit the
/// chain together: a move out of any borrowed slot would steal the buffer.
fn forward(
    pointer: usize,
    owner: &Place,
    tail: &mut [Stmt<CTy>],
    uses: &[usize],
    locals: &[CTy],
    types: &Types<'_>,
    lent: &mut BTreeSet<usize>,
) {
    let mut slot = pointer;
    let mut moves = Vec::new();
    let mut seen = 1;
    for (i, stmt) in tail.iter().enumerate() {
        let one = std::slice::from_ref(stmt);
        if owner
            .local()
            .is_some_and(|l| borrow::written(one, l, owner))
        {
            return;
        }
        if slot == pointer {
            if matches!(stmt, Stmt::Drop(Place::Local(_))) {
                continue;
            }
            let Some((next, EK::Copy(Place::Through(p)))) = binding(stmt) else {
                return;
            };
            if **p != Place::Local(pointer) {
                return;
            }
            slot = next;
            continue;
        }
        // Evaluation of another argument can separate two staging moves.
        // Only the move that consumes this binding belongs to the loan.
        if let Some((next, EK::Move(Place::Local(source)))) = binding(stmt) {
            if *source == slot && uses[slot] == 2 {
                moves.push((i, slot));
                slot = next;
                continue;
            }
        }
        seen += storage::walk_views(stmt, slot, locals, types.plain);
        borrow::any_expr(one, &mut |e| {
            if let EK::Call(Target::Inst(_), args, _) = &e.kind {
                for arg in args {
                    if matches!(arg, Arg::View(Place::Local(l)) if *l == slot)
                        && types.independent(&e.ty)
                    {
                        seen += 1;
                    }
                }
            }
            false
        });
        seen += header_reads(stmt, &tail[i + 1..], slot, owner, uses, types.plain);
        if seen == uses[slot] {
            lent.insert(slot);
            for (index, source) in moves {
                if let Stmt::Let(_, e) | Stmt::Assign(_, e) = &mut tail[index] {
                    e.kind = EK::Copy(Place::Local(source));
                    lent.insert(source);
                }
            }
            return;
        }
    }
}

/// A repacked header may still point into the row. Count its field
/// reads only if its single consumer also finishes before a write.
fn header_reads(
    stmt: &Stmt<CTy>,
    rest: &[Stmt<CTy>],
    slot: usize,
    owner: &Place,
    uses: &[usize],
    plain: &dyn Fn(&CTy) -> bool,
) -> usize {
    let Some((header, EK::MakeStruct(fields))) = binding(stmt) else {
        return 0;
    };
    let reads = fields.iter().filter(|field| {
        matches!(&field.kind, EK::Copy(Place::Field(p, _)) if **p == Place::Local(slot))
    }).count();
    if reads > 0
        && uses[header] == 2
        && borrow::read_before_write(
            rest,
            header,
            |s| owner.local().is_some_and(|l| borrow::written(s, l, owner)),
            plain,
        )
    {
        return reads;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    const TYPES: Types<'static> = Types {
        plain: &scalar,
        parts: &|_| unreachable!(),
    };
    const NO_READERS: &[bool] = &[false; 4];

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

    fn staged_row() -> Func<CTy> {
        let row = CTy::Raw(Box::new(CTy::Int));
        let rows = CTy::Raw(Box::new(row.clone()));
        let pointer = CTy::Lent(Box::new(row.clone()));
        let call = |i, args| e(EK::Call(Target::Inst(i), args, 0));
        let owner = Place::Local(0);
        let dest = Place::Local(3);
        let mut f = func(vec![
            Stmt::Let(
                0,
                Expr {
                    ty: rows.clone(),
                    ..call(0, vec![])
                },
            ),
            Stmt::Let(
                1,
                Expr {
                    ty: pointer.clone(),
                    ..call(1, vec![Arg::View(owner.clone())])
                },
            ),
            Stmt::Let(
                2,
                Expr {
                    ty: row.clone(),
                    ..e(EK::Copy(Place::Through(Box::new(Place::Local(1)))))
                },
            ),
            Stmt::Drop(dest.clone()),
            Stmt::Assign(
                dest.clone(),
                Expr {
                    ty: row.clone(),
                    ..e(EK::Move(Place::Local(2)))
                },
            ),
            Stmt::Expr(call(2, vec![Arg::View(dest.clone())])),
        ]);
        f.locals = vec![rows, pointer, row.clone(), row];
        f.drops = vec![0, 2, 3];
        f
    }

    fn mutate(l: usize) -> Stmt<CTy> {
        Stmt::Expr(e(EK::Call(
            Target::Inst(3),
            vec![Arg::Lend(Place::Local(l))],
            0,
        )))
    }

    #[test]
    fn only_fixed_globals_can_lend_across_callbacks() {
        let mut f = staged_row();
        f.body.truncate(3);
        let Stmt::Let(
            _,
            Expr {
                kind: EK::Call(_, args, _),
                ..
            },
        ) = &mut f.body[1]
        else {
            unreachable!()
        };
        args[0] = Arg::View(Place::Global(0));
        let read = |args| Stmt::Expr(e(EK::Call(Target::Inst(2), args, 0)));
        let row = Arg::View(Place::Local(2));
        let readers = [false, false, true, false];
        f.body.push(read(vec![row.clone()]));
        // Only a fixed global survives an arbitrary callback.
        let mut global = GlobalRow {
            name: "rows".into(),
            top: true,
            mutable: false,
            temp: false,
            binds: None,
        };
        for (mutable, temp, top, fixed) in [
            (false, false, true, true),
            (true, false, true, false),
            (false, true, true, false),
            (false, false, false, false),
        ] {
            global.mutable = mutable;
            global.temp = temp;
            global.top = top;
            let mut callback = f.clone();
            borrow(
                &mut callback,
                NO_READERS,
                std::slice::from_ref(&global),
                &TYPES,
            );
            assert_eq!(callback.is_lent(2), fixed);
        }
        let mut delayed = f.clone();
        delayed.body.insert(3, mutate(0));
        borrow(&mut delayed, &readers, &[], &TYPES);
        assert!(!delayed.is_lent(2));
        let mut sibling = f.clone();
        sibling.body[3] = read(vec![
            row,
            Arg::Value(e(EK::Call(Target::Inst(3), vec![], 0))),
        ]);
        borrow(&mut sibling, &readers, &[], &TYPES);
        assert!(!sibling.is_lent(2));
        borrow(&mut f, &readers, &[], &TYPES);
        assert!(f.is_lent(2));
    }

    #[test]
    fn an_exclusive_parameter_can_lend_a_row_until_the_next_write() {
        let mut f = staged_row();
        f.body.remove(0);
        f.params = vec![(0, Mode::Mut)];
        f.drops = vec![2, 3];
        let mut interrupted = f.clone();
        interrupted.body.insert(4, mutate(0));
        f.body.push(mutate(0));
        borrow(&mut f, NO_READERS, &[], &TYPES);
        assert!(f.is_lent(2) && f.is_lent(3));
        borrow(&mut interrupted, NO_READERS, &[], &TYPES);
        assert_eq!(interrupted.drops, [2, 3]);
    }

    #[test]
    fn a_snapshot_requires_a_stable_owner_and_read_only_destination() {
        let f = staged_row();
        let mut borrowed = f.clone();
        borrow(&mut borrowed, NO_READERS, &[], &TYPES);
        assert_eq!(borrowed.drops, [0]);
        assert!(borrowed.is_lent(2) && borrowed.is_lent(3));
        assert_eq!(borrowed.body.len(), 5);
        assert!(matches!(&borrowed.body[3], Stmt::Assign(_, v)
            if v.kind == EK::Copy(Place::Local(2))));

        for l in [0, 3] {
            let place = Place::Local(l);
            for hazard in [
                mutate(l),
                Stmt::Expr(e(EK::AddrOf(place.clone()))),
                Stmt::Expr(e(EK::Move(place.clone()))),
            ] {
                let mut candidate = f.clone();
                candidate.body.insert(5, hazard);
                let before = candidate.clone();
                borrow(&mut candidate, NO_READERS, &[], &TYPES);
                assert_eq!(candidate, before);
            }
        }
    }

    #[test]
    fn sibling_evaluation_must_preserve_the_owner_and_its_own_moves() {
        let mut f = staged_row();
        let row = f.locals[3].clone();
        f.locals.extend([row.clone(), row.clone()]);
        f.drops.extend([4, 5]);
        f.body.insert(
            3,
            Stmt::Let(
                5,
                Expr {
                    ty: row,
                    ..e(EK::Move(Place::Local(4)))
                },
            ),
        );
        let mut interrupted = f.clone();
        interrupted.body.insert(4, mutate(0));
        let original = interrupted.clone();
        borrow(&mut interrupted, NO_READERS, &[], &TYPES);
        assert_eq!(interrupted, original);

        let sibling = f.body[3].clone();
        borrow(&mut f, NO_READERS, &[], &TYPES);
        assert_eq!(f.drops, [0, 4, 5]);
        assert_eq!(f.body[3], sibling);
    }

    #[test]
    fn a_record_with_storage_can_also_carry_a_loan() {
        let record = CTy::Struct(
            cpl_ty::ty::StructId(cpl_base::ids::ItemNo(1)),
            Default::default(),
            vec![],
        );
        let row = CTy::Raw(Box::new(CTy::Int));
        for (field, independent) in [(CTy::Int, true), (CTy::Lent(Box::new(row.clone())), false)] {
            let types = Types {
                plain: &scalar,
                parts: &|_| vec![row.clone(), field.clone()],
            };
            let mut f = staged_row();
            let Some(Stmt::Expr(call)) = f.body.last_mut() else {
                unreachable!()
            };
            call.ty = record.clone();
            borrow(&mut f, NO_READERS, &[], &types);
            assert_eq!(f.is_lent(3), independent);
        }
    }

    #[test]
    fn a_write_can_follow_the_last_read_but_cannot_split_two_reads() {
        let mut f = staged_row();
        let read = f.body.last().unwrap().clone();
        f.body.push(mutate(0));
        let mut split = f.clone();
        split
            .body
            .push(Stmt::If(e(EK::Bool(true)), vec![read], vec![]));
        borrow(&mut split, NO_READERS, &[], &TYPES);
        assert_eq!(split.drops, [0, 2, 3]);
        borrow(&mut f, NO_READERS, &[], &TYPES);
        assert_eq!(f.drops, [0]);
    }

    #[test]
    fn walking_a_row_requires_the_owner_to_survive_every_yield() {
        let walk = |body, lend, item| {
            let mut f = staged_row();
            f.locals.push(item);
            f.body[5] = Stmt::Region {
                target: Target::Inst(2),
                args: vec![Arg::View(Place::Local(3))],
                var: 4,
                lend,
                bound: false,
                body,
                site: 0,
                body_site: 0,
            };
            f.body.push(mutate(0));
            borrow(&mut f, NO_READERS, &[], &TYPES);
            f.drops
        };
        assert_eq!(walk(vec![], false, CTy::Int), [0]);
        assert_eq!(walk(vec![mutate(0)], false, CTy::Int), [0, 2, 3]);
        assert_eq!(walk(vec![], true, CTy::Int), [0, 2, 3]);
        let row = CTy::Raw(Box::new(CTy::Int));
        assert_eq!(walk(vec![], false, row), [0, 2, 3]);
    }

    #[test]
    fn a_repacked_header_extends_the_loan_to_its_consumer() {
        let mut f = staged_row();
        f.locals.extend([f.locals[3].clone(), CTy::Bool]);
        let field = Place::Field(Box::new(Place::Local(3)), 0);
        f.body
            .push(Stmt::Let(4, e(EK::MakeStruct(vec![e(EK::Copy(field))]))));
        f.body.push(Stmt::Let(
            5,
            e(EK::Call(
                Target::Inst(4),
                vec![Arg::View(Place::Local(4))],
                0,
            )),
        ));
        let mut split = f.clone();
        split.body.insert(split.body.len() - 1, mutate(0));
        borrow(&mut split, NO_READERS, &[], &TYPES);
        assert_eq!(split.drops, [0, 2, 3]);
        borrow(&mut f, NO_READERS, &[], &TYPES);
        assert_eq!(f.drops, [0]);
    }
}
