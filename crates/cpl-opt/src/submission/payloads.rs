//! A match can pack a payload loan for a call. Keep the snapshot if the
//! scrutinee can change before the call finishes. An owned snapshot can
//! still transfer its storage after the packed loan expires.
use super::*;

fn payload(stmt: &Stmt<CTy>) -> Option<(usize, &Place)> {
    let (slot, EK::Copy(place)) = snapshots::binding(stmt)? else {
        return None;
    };
    let Place::Variant(base, _) = storage::field_base(place) else {
        return None;
    };
    Some((slot, base))
}

/// For global scrutinees, forbid even indirect access by the consumer.
/// Track all of them together to bound the work to one call graph walk.
pub(super) fn globals(fs: &mut [Func<CTy>], p: &Program) -> Vec<bool> {
    let mut roots = BTreeSet::new();
    for f in fs.iter() {
        borrow::any_stmt(&f.body, &mut |s| {
            if let Some((_, Place::Global(g))) = payload(s) {
                roots.insert(*g);
            }
            false
        });
    }
    if roots.is_empty() {
        return Vec::new();
    }
    let mut mentions = Vec::with_capacity(fs.len());
    for f in fs.iter_mut() {
        // A capture can carry access to a global through an argument,
        // even into a callee that never names the global itself.
        if borrow::any_expr(
            &f.body,
            &mut |e| matches!(&e.kind, EK::AddrOf(q) | EK::Lent(q) if q.local().is_none()),
        ) {
            return Vec::new();
        }
        let mut global = borrow::any_stmt(&f.body, &mut |s| {
            matches!(
                s,
                Stmt::Region {
                    target: Target::Value(_),
                    ..
                }
            )
        });
        visit_places(&mut f.body, &mut |q| {
            global |= matches!(q.root_mut(), Place::Global(g) if roots.contains(g));
        });
        mentions.push(global);
    }
    cpl_ir::run::CallOrder::reaches(p, fs, mentions)
}

// Follow only straight-line bindings. The packed record has exactly one
// use, a by-value call returning unit, so the loan cannot outlive it.
fn consumer(tail: &[Stmt<CTy>], slot: usize, uses: &[usize]) -> Option<usize> {
    let mut packed = None;
    for (i, s) in tail.iter().take(operands::MAX_DEPTH * 2).enumerate() {
        if matches!(s, Stmt::Drop(Place::Local(_))) {
            continue;
        }
        let (dest, kind) = snapshots::binding(s)?;
        if let EK::MakeStruct(fields) = kind {
            if fields
                .iter()
                .any(|x| matches!(x.kind, EK::Lent(Place::Local(l)) if l == slot))
            {
                if uses[dest] != 2 {
                    return None;
                }
                packed = Some(dest);
            }
        }
        if let (Some(pack), EK::Call(Target::Inst(_), args, _)) = (packed, kind) {
            if args.iter().any(|a| copies_slot(a, pack)) {
                return matches!(s, Stmt::Let(_, e) if e.ty == CTy::Unit).then_some(i);
            }
        }
    }
    None
}

fn stable(base: &Place, span: &mut [Stmt<CTy>], private: &[bool], globals: &[bool]) -> bool {
    if let Place::Local(l) = base {
        return private[*l] && !borrow::written(span, *l, base);
    }
    if !matches!(base, Place::Global(_)) || globals.is_empty() {
        return false;
    }
    let mut touched = false;
    visit_places(span, &mut |p| touched |= p.root_mut() == base);
    !touched
        && !borrow::any_expr(span, &mut |e| {
            matches!(e.kind, EK::Call(Target::Inst(i), ..) if globals[i])
                || matches!(e.kind, EK::CallValue(..) | EK::Call(Target::Value(_), ..))
        })
}

fn copies_slot(arg: &Arg<CTy>, slot: usize) -> bool {
    matches!(arg, Arg::Value(x) if x.kind == EK::Copy(Place::Local(slot)))
}

fn transfer(stmt: &mut Stmt<CTy>, slot: usize, fs: &[Func<CTy>]) -> usize {
    let Stmt::Let(_, call) = stmt else { return 0 };
    let EK::Call(Target::Inst(i), args, _) = &mut call.kind else {
        return 0;
    };
    let callee = &fs[*i];
    let Some(k) = args.iter().position(|a| copies_slot(a, slot)) else {
        return 0;
    };
    if callee.fast.is_none() && !callee.params[k].1.lent() && callee.views.get(k) != Some(&true) {
        if let Arg::Value(value) = &mut args[k] {
            value.kind = EK::Move(Place::Local(slot));
            return 1;
        }
    }
    0
}

pub(super) fn simplify(f: &mut Func<CTy>, fs: &[Func<CTy>], globals: &[bool]) -> usize {
    if !borrow::any_stmt(&f.body, &mut |s| payload(s).is_some()) {
        return 0;
    }
    let private = copies::private_locals(f);
    let mut owned = vec![false; f.locals.len()];
    for &slot in &f.drops {
        owned[slot] = true;
    }
    let uses = storage::uses(f);
    let mut moves = 0;
    let mut lent = BTreeSet::new();
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        let mut tail = block.as_mut_slice();
        while let Some((stmt, rest)) = tail.split_first_mut() {
            tail = rest;
            let Some((slot, base)) = payload(stmt) else {
                continue;
            };
            if !owned[slot] || base.local() == Some(slot) {
                continue;
            }
            let Some(end) = consumer(tail, slot, &uses) else {
                continue;
            };
            if uses[slot] == 2 && stable(base, &mut tail[..=end], &private, globals) {
                lent.insert(slot);
            } else if uses[slot] == 3 {
                if let Some(next) = tail.get_mut(end + 1) {
                    moves += transfer(next, slot, fs);
                }
            }
        }
    });
    moves + storage::mark_lent(f, &lent)
}
