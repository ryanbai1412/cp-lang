//! Transfer a whole buffer at its last read (ownership-v2, p1.7.6 rule 2).
//! Localization can expose new moves after ownership has run: a private
//! top-level slot is now owned by the entry frame.
use crate::borrow::{any_expr, rewrite_blocks};
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;
use cpl_ir::verify::Callee;
use std::collections::BTreeMap;

pub(crate) fn last(f: &mut Func<CTy>, callees: &[Callee], uses: &[usize]) {
    if f.drops.is_empty() {
        return;
    }
    let owned = private_storage(f);
    rewrite_blocks(&mut f.body, &mut |b| {
        transfer_block(b, callees, uses, &owned)
    });
}

/// Frame-owned locals without an outstanding address.
pub(crate) fn private_storage(f: &Func<CTy>) -> Vec<bool> {
    let mut owned = vec![false; f.locals.len()];
    for &l in &f.drops {
        owned[l] = true;
    }
    // An outstanding address can outlive the final direct read.
    any_expr(&f.body, &mut |e| {
        if let EK::AddrOf(p) | EK::Lent(p) = &e.kind {
            if let Some(l) = p.local() {
                owned[l] = false;
            }
        }
        false
    });
    owned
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
        if let Stmt::Let(_, e) = s {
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

/// A binding takes its value. A normal call takes by-value arguments
/// except those it views. Mutable loans are separate arguments (`Lend`)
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
