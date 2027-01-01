//! Transfer a whole buffer at its last read (ownership-v2, p1.7.6 rule 2).
//! Localization can expose new moves after ownership has run: a private
//! top-level slot is now owned by the entry frame.
use crate::borrow::{rewrite_blocks, unaddressed};
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;
use cpl_ir::verify::Callee;
use std::collections::BTreeMap;

pub(crate) fn last(f: &mut Func<CTy>, callees: &[Callee], uses: &[usize]) {
    if f.drops.is_empty() {
        return;
    }
    let owned = unaddressed(f, f.drops.iter().copied());
    rewrite_blocks(&mut f.body, &mut |b| {
        transfer_block(b, callees, uses, &owned)
    });
}

/// Count from an unconditional initialization in this block, so each
/// iteration sets the slot before consuming it. A single remaining mention
/// rules out reads on other paths and other arguments of this same call.
/// Whole-slot cleanup after a move is harmless. Field drops still count.
fn transfer_block(b: &mut [Stmt<CTy>], callees: &[Callee], uses: &[usize], owned: &[bool]) {
    let mut drops = BTreeMap::new();
    for s in b.iter() {
        if let Stmt::Drop(Place::Local(l)) = s {
            *drops.entry(*l).or_insert(0) += 1;
        }
    }
    let mut remaining = BTreeMap::new();
    for s in b {
        if let Some(e) = owned_value(s) {
            for_each_owned(e, callees, |x| {
                let EK::Copy(Place::Local(l)) = x.kind else {
                    return;
                };
                if remaining.get(&l) == Some(&1) {
                    x.kind = EK::Move(Place::Local(l));
                }
            });
        }
        if matches!(s, Stmt::Drop(Place::Local(_))) {
            continue;
        }
        if let Stmt::Let(l, _) | Stmt::Assign(Place::Local(l), _) = s {
            if owned[*l] {
                remaining.insert(*l, uses[*l] - drops.get(l).copied().unwrap_or(0));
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
}

/// A binding takes its value. A mutable lender also runs its body
/// exactly once (R05.6.3). Check the remaining count *before* entering
/// the region, so a use in its arguments or anywhere else in the body
/// rules out the transfer. A generator can run its body many times.
fn owned_value(stmt: &mut Stmt<CTy>) -> Option<&mut Expr<CTy>> {
    if let Stmt::Let(_, value) = stmt {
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
fn for_each_owned(e: &mut Expr<CTy>, callees: &[Callee], transfer: impl Fn(&mut Expr<CTy>)) {
    let EK::Call(Target::Inst(i), args, _) = &mut e.kind else {
        return transfer(e);
    };
    let callee = &callees[*i];
    if callee.fast {
        return;
    }
    for (arg, &view) in args.iter_mut().zip(&callee.views) {
        if let (Arg::Value(x), false) = (arg, view) {
            transfer(x);
        }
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
        transfer_block(&mut body, &[], &uses, &[true, false]);
        assert_eq!(body[1], region(true, vec![], moved));

        for mut body in [
            vec![init.clone(), write, read],
            vec![init.clone(), region(false, vec![], copy.clone())],
            vec![init, region(true, vec![Arg::View(src)], copy)],
        ] {
            let original = body.clone();
            let uses = crate::local_uses(2, &[], &mut body);
            transfer_block(&mut body, &[], &uses, &[true, false]);
            assert_eq!(body, original);
        }
    }
}
