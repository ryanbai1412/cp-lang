//! What running a body touches outside it, as a fact of the body alone (ownership.md §2):
//! read by every body that calls it or holds it as a value.
use super::{base, is_fn, pl, uses_in, Bodies, Step, Touch, Use, Var};
use cpl_ir::ir::{Func, Place, Target};
use cpl_ty::ty::{FnId, SetTy, Ty};
use std::collections::BTreeSet;

/// What running a body touches outside it, as a fact of the body alone: top-level state, each
/// of its captures by position (`(writes, capture, path)`, in its maker's terms once named),
/// and the declared fns it calls, whose own touches a reader adds.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Reach {
    pub(super) globals: Touch,
    pub(super) caps: BTreeSet<(bool, usize, Vec<Step>)>,
    pub(super) calls: BTreeSet<FnId>,
    /// Resolve these at the reader so facts need only this body's own IR.
    pub(super) callbacks: Vec<SetTy>,
}

/// Body `i`'s [`Reach`]. Only the file's top-level code names a global slot; any other body's
/// `Place::Global` is its own (R02.10.3).
pub(crate) fn reach(b: &Bodies, i: usize) -> Reach {
    let f = b.funcs[i];
    let top = b.top_code(i);
    let mut r = Reach::default();
    let mut uses = Vec::new();
    uses_in(&f.body, &mut uses);
    for u in uses {
        let (p, write) = match u {
            Use::Read(p) => (p, false),
            Use::Write(p) => (p, true),
            Use::Call(Target::Fn(c)) => {
                r.calls.insert(c.decl);
                continue;
            }
            Use::Call(_) => continue,
            Use::CallValue(g) => {
                if let Ty::Fn(_, _, set) = &g.ty {
                    r.callbacks.push(set.clone());
                }
                continue;
            }
        };
        if !top && matches!(base(p), Place::Global(_)) {
            continue;
        }
        let Some(q) = pl(b, p) else { continue };
        if write {
            let log = b.log.at(&f.name);
            cpl_base::ev!(log, Own, Debug, "touch.write", var = format!("{:?}", q.var));
        }
        match (q.var, write) {
            (Var::Global(_), true) => r.globals.writes.insert(q),
            (Var::Global(_), false) => r.globals.reads.insert(q),
            (Var::Local(l), _) => {
                let cap = f.params[..f.n_captures].iter().position(|(x, _)| *x == l);
                cap.is_some_and(|k| r.caps.insert((write, k, q.path)))
            }
        };
    }
    r
}

/// Whether body `f` takes a fn among its parameters, past its captures.
pub(crate) fn takes_fn(f: &Func<Ty>) -> bool {
    (f.params[f.n_captures..].iter()).any(|(l, _)| f.locals.get(*l).is_some_and(is_fn))
}
