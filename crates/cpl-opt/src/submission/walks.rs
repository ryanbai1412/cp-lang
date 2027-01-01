//! A walk inside a generator normally snapshots a mutable global: the
//! consumer can replace it at a yield. Recover a view when every write
//! finishes outside calls that could enter the generator.
use super::*;
use cpl_ir::run::CallOrder;

pub(super) fn stable(fs: &mut [Func<CTy>], p: &Program) -> Vec<bool> {
    let mut mentions = vec![0usize; p.globals.len()];
    let mut accounted = vec![0usize; p.globals.len()];
    let mut generators = vec![false; fs.len()];
    for (i, f) in fs.iter_mut().enumerate() {
        // The place visitor skips region targets. Only a local callable
        // can be ignored here without hiding another global access.
        if borrow::any_stmt(&f.body, &mut |stmt| {
            matches!(stmt, Stmt::Region { target: Target::Value(v), .. }
                if !matches!(v.kind, EK::Copy(Place::Local(_))))
        }) {
            return Vec::new();
        }
        visit_places(&mut f.body, &mut |q| {
            if let Place::Global(g) = q.root_mut() {
                mentions[*g] += 1;
            }
        });
        borrow::any_expr(&f.body, &mut |e| {
            if let EK::Copy(Place::Global(g)) = e.kind {
                accounted[g] += 1;
                generators[i] |= f.region.is_some();
            }
            false
        });
    }
    if !generators.contains(&true) {
        return Vec::new();
    }

    let reaches = CallOrder::reaches(p, fs, generators);
    account_entry(&fs[p.main].body, fs, &reaches, &mut accounted);
    mentions
        .into_iter()
        .zip(accounted)
        .map(|(all, known)| all == known)
        .collect()
}

/// Branches and loops in main run between calls. Stop at a region:
/// its body is a consumer that may run while a generator is suspended.
/// Any unaccounted place, including a projection, vetoes borrowing.
fn account_entry(block: &[Stmt<CTy>], fs: &[Func<CTy>], reaches: &[bool], accounted: &mut [usize]) {
    for stmt in block {
        match stmt {
            Stmt::Assign(Place::Global(g), _) | Stmt::Drop(Place::Global(g)) => accounted[*g] += 1,
            Stmt::Let(_, call) | Stmt::Expr(call) => {
                let Expr {
                    kind: EK::Call(Target::Inst(i), args, _),
                    ..
                } = call
                else {
                    continue;
                };
                let completed_write = !reaches[*i] && fs[*i].ret == CTy::Unit;
                for arg in args {
                    match arg {
                        Arg::View(Place::Global(g)) => accounted[*g] += 1,
                        Arg::Lend(Place::Global(g)) if completed_write => accounted[*g] += 1,
                        Arg::Value(_) | Arg::View(_) | Arg::Lend(_) => {}
                    }
                }
            }
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => {
                account_entry(a, fs, reaches, accounted);
                account_entry(b, fs, reaches, accounted);
            }
            Stmt::Switch(_, arms) => {
                for arm in arms {
                    account_entry(arm, fs, reaches, accounted);
                }
            }
            Stmt::Assign(..)
            | Stmt::Drop(_)
            | Stmt::Region { .. }
            | Stmt::Yield(_)
            | Stmt::LendOut(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Event(_)
            | Stmt::Fact(_) => {}
        }
    }
}

pub(super) fn borrow_source(f: &mut Func<CTy>, stable: &[bool]) {
    if f.region.is_none() || stable.is_empty() {
        return;
    }
    let uses = storage::uses(f);
    let mut lent = BTreeSet::new();
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        for pair in block.windows(2) {
            let Stmt::Let(
                slot,
                Expr {
                    kind: EK::Copy(Place::Global(g)),
                    ..
                },
            ) = &pair[0]
            else {
                continue;
            };
            // The global survives the entire generator call, including all
            // callbacks. Even a borrowed row can live through the inner walk.
            let Stmt::Region { args, .. } = &pair[1] else {
                continue;
            };
            if stable[*g] && uses[*slot] == 2 && args.contains(&Arg::View(Place::Local(*slot))) {
                lent.insert(*slot);
            }
        }
    });
    storage::mark_lent(f, &lent);
}
