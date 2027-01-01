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

    // Account for whole-slot initialization and mutations only at the
    // entry's outermost level. A nested statement could be a callback.
    // Any unaccounted use (including an address or a projection) vetoes
    // borrowing, even if only one branch can reach it.
    let reaches = CallOrder::reaches(p, fs, generators);
    for stmt in &fs[p.main].body {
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
                if reaches[*i] || fs[*i].ret != CTy::Unit {
                    continue;
                }
                for arg in args {
                    if let Arg::Lend(Place::Global(g)) = arg {
                        accounted[*g] += 1;
                    }
                }
            }
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Assign(..)
            | Stmt::Drop(_)
            | Stmt::If(..)
            | Stmt::Loop(..)
            | Stmt::Switch(..)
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
    mentions
        .into_iter()
        .zip(accounted)
        .map(|(all, known)| all == known)
        .collect()
}

pub(super) fn borrow_source(f: &mut Func<CTy>, stable: &[bool], p: &Program) {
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
            if stable[*g]
                && uses[*slot] == 2
                && storage::walk_views(&pair[1], *slot, &f.locals, &|t| p.plain(t)) == 1
            {
                lent.insert(*slot);
            }
        }
    });
    storage::mark_lent(f, &lent);
}
