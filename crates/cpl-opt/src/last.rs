//! Transfer owned storage at its last read (ownership-v2, p1.7.6 rule 2).
//! Localization can expose new moves after ownership has run: a private
//! top-level slot is now owned by the entry frame.
use crate::borrow::{rewrite_blocks, unaddressed};
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;
use cpl_ir::verify::Callee;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn last(f: &mut Func<CTy>, callees: &[Callee], uses: &[usize]) -> usize {
    if f.drops.is_empty() {
        return 0;
    }
    let mut moves = 0;
    let owned = unaddressed(f, f.drops.iter().copied());
    rewrite_blocks(&mut f.body, &mut |b| {
        moves += transfer_block(b, callees, uses, &owned, &f.lent);
    });
    moves
}

/// Count from an unconditional initialization in this block, so each
/// iteration sets the slot before consuming it. A single remaining mention
/// rules out reads on other paths and other arguments of this same call.
/// Whole-slot cleanup after a move is harmless. Field drops still count.
fn transfer_block(
    b: &mut [Stmt<CTy>],
    callees: &[Callee],
    uses: &[usize],
    owned: &[bool],
    lent: &[bool],
) -> usize {
    let mut moves = 0;
    let mut drops = BTreeMap::new();
    let mut fields = BTreeMap::<usize, BTreeSet<usize>>::new();
    for s in b.iter() {
        if let Stmt::Drop(Place::Local(l)) = s {
            *drops.entry(*l).or_insert(0) += 1;
        }
        if let Some((owner, field)) = unpacked_field(s, lent).filter(|(l, _)| owned[*l]) {
            fields.entry(owner).or_default().insert(field);
        }
    }
    let mentions = |l: usize| uses[l] - drops.get(&l).copied().unwrap_or(0);
    // One initialization plus one owning read per distinct direct field
    // accounts for every mention. A duplicate, loan, or use on another
    // path increases the mention count without adding a distinct field.
    fields.retain(|&l, indices| indices.len() + 1 == mentions(l));
    let mut remaining = BTreeMap::new();
    for s in b {
        if let Some(e) = owned_value(s, lent) {
            for_each_owned(e, callees, |x| {
                let EK::Copy(place) = &x.kind else {
                    return;
                };
                let Some(l) = place.local() else {
                    return;
                };
                let Some(&left) = remaining.get(&l) else {
                    return;
                };
                let unpack = matches!(place, Place::Field(base, _) if **base == Place::Local(l))
                    && ((left == 1 && mentions(l) == 2) || fields.contains_key(&l));
                if unpack || (left == 1 && *place == Place::Local(l)) {
                    x.kind = EK::Move(place.clone());
                    moves += 1;
                }
            });
        }
        if matches!(s, Stmt::Drop(Place::Local(_))) {
            continue;
        }
        if let Stmt::Let(l, _) | Stmt::Assign(Place::Local(l), _) = s {
            if owned[*l] {
                remaining.insert(*l, mentions(*l));
            }
        }
        if !remaining.is_empty() {
            visit_places(std::slice::from_mut(s), &mut |p| {
                if let Some(n) = p.local().and_then(|l| remaining.get_mut(&l)) {
                    *n -= 1;
                }
            });
        }
    }
    moves
}

fn unpacked_field(stmt: &Stmt<CTy>, lent: &[bool]) -> Option<(usize, usize)> {
    let Stmt::Let(dest, value) = stmt else {
        return None;
    };
    let EK::Copy(Place::Field(base, index)) = &value.kind else {
        return None;
    };
    let Place::Local(owner) = **base else {
        return None;
    };
    (lent.get(*dest) != Some(&true)).then_some((owner, *index))
}

/// An owning binding takes its value. A mutable lender also runs its body
/// exactly once (R05.6.3). Check the remaining count *before* entering
/// the region, so a use in its arguments or anywhere else in the body
/// rules out the transfer. A generator can run its body many times.
fn owned_value<'a>(stmt: &'a mut Stmt<CTy>, lent: &[bool]) -> Option<&'a mut Expr<CTy>> {
    if let Stmt::Let(l, value) = stmt {
        if lent.get(*l) == Some(&true) && matches!(value.kind, EK::Copy(_) | EK::MakeStruct(_)) {
            return None;
        }
        return Some(value);
    }
    let Stmt::Region {
        lend: true,
        var,
        body,
        ..
    } = stmt
    else {
        return None;
    };
    let Stmt::Assign(Place::Local(dest), value) = body.last_mut()? else {
        return None;
    };
    (*dest == *var).then_some(value)
}

/// A normal call takes by-value arguments except those it views.
/// Mutable loans are separate arguments (`Lend`)
/// and fast calls have their own lowering.
fn for_each_owned(e: &mut Expr<CTy>, callees: &[Callee], mut transfer: impl FnMut(&mut Expr<CTy>)) {
    let EK::Call(Target::Inst(i), args, _) = &mut e.kind else {
        return owned_fields(e, &mut transfer);
    };
    let callee = &callees[*i];
    if callee.fast {
        return;
    }
    for (arg, &view) in args.iter_mut().zip(&callee.views) {
        if let (Arg::Value(x), false) = (arg, view) {
            owned_fields(x, &mut transfer);
        }
    }
}

/// Constructing an owned record takes its fields by value. The remaining
/// count still includes the entire statement, so repeated fields and uses
/// in sibling arguments prevent a move.
fn owned_fields(value: &mut Expr<CTy>, transfer: &mut impl FnMut(&mut Expr<CTy>)) {
    if let EK::MakeStruct(fields) = &mut value.kind {
        for field in fields {
            owned_fields(field, transfer);
        }
    } else {
        transfer(value);
    }
}

pub(crate) fn root(p: &Place<CTy>) -> &Place<CTy> {
    match p {
        Place::Walked(gen, ..) => match *gen {},
        Place::Field(b, _)
        | Place::Variant(b, _)
        | Place::Deref(b)
        | Place::Slot(b, _)
        | Place::Through(b) => root(b),
        Place::Local(_) | Place::Global(_) | Place::Named(_) => p,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::e;

    #[test]
    fn packing_requires_a_unique_last_read_and_an_owned_destination() {
        let init = Stmt::Let(0, e(EK::MakeStruct(vec![])));
        let read = e(EK::Copy(Place::Local(0)));
        let pack = |fields| Stmt::Let(1, e(EK::MakeStruct(fields)));
        let run = |mut body: Vec<_>, lent| {
            let uses = crate::local_uses(2, &[], &mut body);
            transfer_block(&mut body, &[], &uses, &[true, false], &[false, lent]);
            body
        };
        let unique = vec![init.clone(), pack(vec![read.clone()])];
        assert_eq!(run(unique.clone(), true), unique);
        assert_eq!(
            run(unique.clone(), false)[1],
            pack(vec![e(EK::Move(Place::Local(0)))])
        );
        let repeated = vec![init, pack(vec![read.clone(), read.clone()])];
        assert_eq!(run(repeated.clone(), false), repeated);
        let mut retained = unique;
        retained.push(Stmt::Expr(read));
        assert_eq!(run(retained.clone(), false), retained);
    }

    #[test]
    fn only_an_exclusive_unpack_can_take_a_field() {
        let owner = Place::Local(0);
        let field = Place::Field(Box::new(owner.clone()), 1);
        let init = Stmt::Assign(owner.clone(), e(EK::MakeStruct(vec![])));
        let unpack = Stmt::Let(1, e(EK::Copy(field.clone())));
        let drop = Stmt::Drop(owner.clone());
        let run = |mut body: Vec<_>, lent| {
            let uses = crate::local_uses(2, &[], &mut body);
            transfer_block(&mut body, &[], &uses, &[true, false], &[false, lent]);
            body
        };
        let body = vec![init.clone(), unpack.clone(), drop];
        assert_eq!(
            run(body.clone(), false)[1],
            Stmt::Let(1, e(EK::Move(field)))
        );
        assert_eq!(run(body.clone(), true), body);

        let read = Stmt::Expr(e(EK::Copy(owner)));
        for body in [
            vec![init.clone(), read.clone(), unpack.clone()],
            vec![init.clone(), unpack.clone(), read],
            vec![init, Stmt::Loop(vec![unpack], vec![], 0)],
        ] {
            assert_eq!(run(body.clone(), false), body);
        }
    }

    #[test]
    fn unpack_requires_distinct_owned_fields_and_no_other_read() {
        let owner = Place::Local(0);
        let init = Stmt::Assign(owner.clone(), e(EK::MakeStruct(vec![])));
        let read = |dest, index| {
            Stmt::Let(
                dest,
                e(EK::Copy(Place::Field(Box::new(owner.clone()), index))),
            )
        };
        let run = |mut body: Vec<_>, lent| {
            let uses = crate::local_uses(3, &[], &mut body);
            transfer_block(
                &mut body,
                &[],
                &uses,
                &[true, false, false],
                &[false, lent, false],
            );
            body
        };
        let pair = vec![init.clone(), read(1, 0), read(2, 1)];
        assert_eq!(run(pair.clone(), true), pair);
        let repeated = vec![init, read(1, 0), read(2, 0)];
        assert_eq!(run(repeated.clone(), false), repeated);
        let mut retained = pair;
        retained.push(Stmt::Expr(e(EK::Copy(owner))));
        assert_eq!(run(retained.clone(), false), retained);
    }

    #[test]
    fn only_a_single_exclusive_store_transfers_the_source() {
        let src = Place::Local(0);
        let store = |kind| Stmt::Assign(Place::Local(1), e(kind));
        let copy = store(EK::Copy(src.clone()));
        let moved = store(EK::Move(src.clone()));
        let region = |lend, args, value| Stmt::Region {
            target: Target::Inst(0),
            args,
            var: 1,
            lend,
            bound: false,
            body: vec![Stmt::Drop(Place::Local(1)), value],
            site: 0,
            body_site: 0,
        };
        let init = Stmt::Let(0, e(EK::Bool(true)));
        let read = Stmt::Expr(e(EK::Copy(src.clone())));
        let write = region(true, vec![], copy.clone());
        let mut body = vec![init.clone(), write.clone()];
        let uses = crate::local_uses(2, &[], &mut body);
        transfer_block(&mut body, &[], &uses, &[true, false], &[]);
        assert_eq!(body[1], region(true, vec![], moved));

        for mut body in [
            vec![init.clone(), write, read],
            vec![init.clone(), region(false, vec![], copy.clone())],
            vec![init, region(true, vec![Arg::View(src)], copy)],
        ] {
            let original = body.clone();
            let uses = crate::local_uses(2, &[], &mut body);
            transfer_block(&mut body, &[], &uses, &[true, false], &[]);
            assert_eq!(body, original);
        }
    }
}
