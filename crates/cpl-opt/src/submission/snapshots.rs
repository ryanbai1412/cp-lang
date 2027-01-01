//! Localization can expose an immutable owner after ownership has
//! materialized a snapshot of a lent result. Keep that result borrowed
//! through the moves that stage a read-only binding.
use super::*;

/// Count only reads which cannot move, mutate or take an address.
/// A repacked header reads the same fields as the original view.
fn reads(f: &Func<CTy>) -> Vec<usize> {
    let mut reads = vec![0; f.locals.len()];
    borrow::any_expr(&f.body, &mut |e| {
        if let EK::Call(Target::Inst(_), args, _) = &e.kind {
            for arg in args {
                if let Arg::View(Place::Local(l)) = arg {
                    reads[*l] += 1;
                }
            }
        }
        if let EK::Copy(Place::Field(base, _)) = &e.kind {
            if let Place::Local(l) = **base {
                reads[l] += 1;
            }
        }
        false
    });
    reads
}

/// A frame owner initialized outside loops, with no other mentions
/// except reads, stays alive until the frame exits. Count drops here:
/// storage simplification has already removed empty initial drops.
fn stable_owners(f: &Func<CTy>, uses: &[usize], reads: &[usize]) -> Vec<bool> {
    let mut owners = vec![false; f.locals.len()];
    for s in &f.body {
        if let Stmt::Let(l, _) | Stmt::Assign(Place::Local(l), _) = s {
            owners[*l] = uses[*l] == 1 + reads[*l];
        }
    }
    let mut stable = vec![false; f.locals.len()];
    for &l in &f.drops {
        stable[l] = owners[l];
    }
    stable
}

/// A lent result can refer to any viewed argument. Require every
/// possible source to survive the frame and exclude mutable loans.
fn stable_result(e: &Expr<CTy>, owners: &[bool]) -> bool {
    let (CTy::Lent(_), EK::Call(Target::Inst(_), args, _)) = (&e.ty, &e.kind) else {
        return false;
    };
    args.iter().any(|a| matches!(a, Arg::View(_)))
        && args.iter().all(|a| match a {
            Arg::View(p) => matches!(p, Place::Local(owner) if owners[*owner]),
            Arg::Value(v) => scalar(&v.ty),
            Arg::Lend(_) => false,
        })
}

pub(super) fn borrow(f: &mut Func<CTy>) {
    if !f.locals.iter().any(|t| matches!(t, CTy::Lent(_))) {
        return;
    }
    let mut uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    let reads = reads(f);
    let owners = stable_owners(f, &uses, &reads);
    let mut pointers = vec![false; f.locals.len()];
    // Drops of the snapshot itself will disappear. Its source has
    // already been checked with every drop still counted.
    borrow::any_stmt(&f.body, &mut |s| {
        if let Stmt::Drop(Place::Local(l)) = s {
            uses[*l] -= 1;
        }
        if let Stmt::Let(l, e) = s {
            pointers[*l] = stable_result(e, &owners);
        }
        false
    });
    let mut lent = BTreeSet::new();
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        for i in 0..block.len() {
            let (Stmt::Let(slot, value) | Stmt::Assign(Place::Local(slot), value)) = &block[i]
            else {
                continue;
            };
            let EK::Copy(Place::Through(base)) = &value.kind else {
                continue;
            };
            let Place::Local(pointer) = **base else {
                continue;
            };
            if pointers[pointer] && uses[pointer] == 2 {
                forward(*slot, &mut block[i + 1..], &uses, &reads, &mut lent);
            }
        }
    });
    storage::mark_lent(f, &lent);
}

/// Intermediate slots have one definition and one immediate move.
/// The last has one definition and only reads. Commit the whole chain
/// together: a move out of any borrowed slot would steal the buffer.
fn forward(
    mut slot: usize,
    tail: &mut [Stmt<CTy>],
    uses: &[usize],
    reads: &[usize],
    lent: &mut BTreeSet<usize>,
) {
    let mut transfers = Vec::new();
    for stmt in tail {
        if matches!(stmt, Stmt::Drop(Place::Local(_))) {
            continue;
        }
        let (Stmt::Let(next, e) | Stmt::Assign(Place::Local(next), e)) = stmt else {
            break;
        };
        if uses[slot] != 2 || e.kind != EK::Move(Place::Local(slot)) {
            break;
        }
        transfers.push((slot, e));
        slot = *next;
    }
    if uses[slot] == 1 + reads[slot] {
        lent.insert(slot);
        for (source, e) in transfers {
            e.kind = EK::Copy(Place::Local(source));
            lent.insert(source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    #[test]
    fn a_snapshot_requires_a_stable_owner_and_read_only_destination() {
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
        let mut borrowed = f.clone();
        borrow(&mut borrowed);
        assert_eq!(borrowed.drops, [0]);
        assert!(borrowed.is_lent(2) && borrowed.is_lent(3));
        assert_eq!(borrowed.body.len(), 5);
        assert!(matches!(&borrowed.body[3], Stmt::Assign(_, v)
            if v.kind == EK::Copy(Place::Local(2))));

        for place in [owner, dest] {
            for hazard in [
                Stmt::Expr(call(3, vec![Arg::Lend(place.clone())])),
                Stmt::Expr(e(EK::AddrOf(place.clone()))),
                Stmt::Expr(e(EK::Move(place.clone()))),
            ] {
                let mut candidate = f.clone();
                candidate.body.insert(5, hazard);
                let before = candidate.clone();
                borrow(&mut candidate);
                assert_eq!(candidate, before);
            }
        }
    }
}
