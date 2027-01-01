//! Transfer a whole buffer at its last read (ownership-v2, p1.7.6 rule 2).
//! Localization can expose new moves after ownership has run: a private
//! top-level slot is now owned by the entry frame.
use crate::borrow::{any_expr, retain, rewrite_blocks};
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;
use cpl_ir::verify::Callee;

pub(crate) fn last(f: &mut Func<CTy>, callees: &[Callee]) {
    if f.drops.is_empty() {
        return;
    }
    let mut owned = vec![false; f.locals.len()];
    for &l in &f.drops {
        owned[l] = true;
    }
    for &(l, _) in &f.params {
        owned[l] = false;
    }
    let mut total = vec![0; owned.len()];
    references(&f.body, |l| total[l] += 1);
    rewrite_blocks(&mut f.body, &|b| {
        for k in 0..b.len() {
            let (before, tail) = b.split_at_mut(k);
            let Stmt::Let(_, e) = &mut tail[0] else {
                continue;
            };
            for_each_owned(e, callees, |x| {
                let EK::Copy(Place::Local(l)) = x.kind else {
                    return;
                };
                if owned[l] && last_read(before, l, total[l]) {
                    x.kind = EK::Move(Place::Local(l));
                }
            });
        }
    });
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

/// Every path through this block sets the slot before consuming it, even
/// on a loop back edge. All but one mention must fall in that stretch:
/// this rules out another argument reading or writing the same slot as
/// well as any later use. An outstanding address could outlive the read.
fn last_read(before: &[Stmt<CTy>], l: usize, total: usize) -> bool {
    let Some(start) = before
        .iter()
        .rposition(|s| matches!(s, Stmt::Let(x, _) | Stmt::Assign(Place::Local(x), _) if *x == l))
    else {
        return false;
    };
    let span = &before[start..];
    let mut held =
        |e: &Expr<CTy>| matches!(&e.kind, EK::AddrOf(p) | EK::Lent(p) if p.local() == Some(l));
    if any_expr(span, &mut held) {
        return false;
    }
    let mut uses = 0;
    references(span, |x| uses += usize::from(l == x));
    uses + 1 == total
}

/// Count references to slots, ignoring cleanup of a whole, possibly
/// moved-out slot. A drop of a field still needs the containing value.
fn references(b: &[Stmt<CTy>], mut visit: impl FnMut(usize)) {
    let mut b = b.to_vec();
    retain(&mut b, &|s| !matches!(s, Stmt::Drop(Place::Local(_))));
    visit_places(&mut b, &mut |p| {
        if let Some(l) = p.local() {
            visit(l);
        }
    });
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
