//! What running a body touches outside it, as a fact of the body alone (ownership.md §2):
//! read by every body that calls it or holds it as a value.
use super::{is_fn, pl, uses_in, Bodies, Conflicts, Pl, Touch, Use, Var};
use crate::check::place::Step;
use crate::generic::SetArgs;
use cpl_ir::ir::{Func, FuncKey, Place, Target};
use cpl_ty::ty::{FnId, SetTy, Ty};
use std::collections::BTreeSet;

/// What running a body touches outside it, as a fact of the body alone: top-level state, each
/// of its captures by position (`(writes, capture, path)`, in its maker's terms once named),
/// and the declared fns it calls, whose own touches a reader adds.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Reach {
    pub(super) globals: Touch,
    pub(super) caps: BTreeSet<(bool, usize, Vec<Step>)>,
    /// Retain each call's set arguments so a forwarded callback is resolved
    /// at the call that runs it, not every time the value changes hands.
    pub(super) calls: Vec<(FnId, Vec<SetTy>)>,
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
                r.calls.push((c.decl, c.sets.clone()));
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
        if !top && matches!(p.root(), Place::Global(_)) {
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

type Visited = BTreeSet<(FuncKey, Vec<BTreeSet<FuncKey>>)>;

impl Conflicts<'_> {
    pub(super) fn direct_touch(&self, target: Option<&Target<Ty>>) -> Touch {
        let Some(Target::Fn(call)) = target else {
            return Touch::default();
        };
        let args = SetArgs {
            sets: &call.sets,
            caller: None,
        };
        self.body_touch(
            &FuncKey::Decl(call.decl),
            &[],
            Some(&args),
            &mut BTreeSet::new(),
        )
    }
    /// What running body `k` touches in this body's terms: top-level state, and its captures
    /// as `caps` names them; the bodies it calls by name included. Read from `k`'s facts.
    pub(super) fn body_touch(
        &self,
        k: &FuncKey,
        caps: &[Option<Pl>],
        args: Option<&SetArgs<'_>>,
        seen: &mut Visited,
    ) -> Touch {
        let mut t = Touch::default();
        // Two calls of the same helper may invoke different functions. Key
        // recursion by the possible bodies, not the growing chain of callers.
        let members = args
            .into_iter()
            .flat_map(|a| a.sets.iter().map(|s| self.b.members_at(s, a.caller)))
            .collect();
        if !seen.insert((k.clone(), members)) {
            return t;
        }
        let Some(f) = self.b.facts(k) else { return t };
        t.add(&f.reach.globals);
        for (write, c, path) in &f.reach.caps {
            let Some(Some(mut p)) = caps.get(*c).cloned() else {
                continue;
            };
            p.path.extend(path.iter().copied());
            match write {
                true => t.writes.insert(p),
                false => t.reads.insert(p),
            };
        }
        for set in &f.reach.callbacks {
            for callback in self.b.members_at(set, args) {
                t.add(&self.body_touch(&callback, &[], None, seen));
            }
        }
        for (g, sets) in &f.reach.calls {
            let frame = SetArgs { sets, caller: args };
            t.add(&self.body_touch(&FuncKey::Decl(*g), &[], Some(&frame), seen));
        }
        t
    }
}
