//! Where each instance link reached is said to be reached from, read once the closure is
//! done, so the order link happened to make instances in never picks the call.

use crate::reach::{Reach, Via};
use cpl_next_base::ids::SourceId;
use cpl_next_ir::ir::FuncKey;
use cpl_next_ir::prog::InstKey;
use cpl_next_ty::ty::{FnId, Ty};
use std::collections::BTreeSet;

/// A call link made: the instance it is in, the one it calls and its site.
pub(crate) type Call = (usize, usize, Option<SourceId>);
/// An instance asked for: the fn and its type arguments, with the call that asked.
pub(crate) type Ask = ((FnId, Vec<Ty>), usize, Option<SourceId>);

/// `reached` with each instance's [`Via`]: the route the source reads first, depth first from
/// the top level with each body's calls in order (R08.2.13).
pub(crate) fn placed(
    reached: Vec<Reach>,
    keys: &[InstKey],
    calls: &[Call],
    asks: &[Ask],
) -> Vec<Reach> {
    let n = keys.len();
    let mut out: Vec<Vec<(usize, Option<SourceId>)>> = vec![Vec::new(); n];
    for (from, to, at) in calls.iter().filter(|c| c.0 < n && c.1 < n) {
        out[*from].push((*to, at.clone()));
    }
    let mut order = vec![usize::MAX; n];
    let mut up: Vec<Option<(usize, Option<SourceId>)>> = vec![None; n];
    let mut next = 0;
    for root in 0..n {
        let mut stack = vec![(root, None)];
        while let Some((i, by)) = stack.pop() {
            if order[i] != usize::MAX {
                continue;
            }
            (order[i], up[i], next) = (next, by, next + 1);
            stack.extend(
                out[i]
                    .iter()
                    .rev()
                    .map(|(j, at)| (*j, Some((i, at.clone())))),
            );
        }
    }
    let via = |g: FnId, ts: &Vec<Ty>| {
        let first = (asks.iter())
            .filter(|(a, i, _)| a.0 == g && a.1 == *ts && *i < n)
            .min_by_key(|(_, i, _)| order[*i]);
        let Some((_, i, at)) = first else {
            return Via {
                at: None,
                through: vec![g],
            };
        };
        let (mut at, mut i) = (at.clone(), *i);
        let mut through = vec![g];
        let mut seen = BTreeSet::new();
        while seen.insert(i) && !keys[i].targs.is_empty() {
            if let FuncKey::Decl(f) | FuncKey::Ctx(f, _) = keys[i].func {
                through.push(f);
            }
            let Some((p, s)) = up[i].clone() else {
                break;
            };
            (at, i) = (s, p);
        }
        through.reverse();
        through.dedup();
        Via { at, through }
    };
    (reached.into_iter())
        .map(|r| match r {
            Reach::Instance(g, ts, _) => {
                let v = via(g, &ts);
                Reach::Instance(g, ts, v)
            }
            r => r,
        })
        .collect()
}
