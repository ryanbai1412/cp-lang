//! What running a body touches outside it, as a fact of the body alone (ownership.md §2):
//! read by every body that calls it or holds it as a value.
use super::conflicts::{is_fn, uses_in, Use};
use super::place::{pl, Pl, Step};
use super::{Bodies, Var};
use crate::check::{named, root};
use crate::generic::SetArgs;
use cpl_ir::ir::{Expr, Func, FuncKey, Place, Target, EK};
use cpl_ty::ty::{FnId, SetTy, Ty};
use std::collections::{BTreeMap, BTreeSet};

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

/// The places a use reads and writes.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Touch {
    pub(super) reads: BTreeSet<Pl>,
    pub(super) writes: BTreeSet<Pl>,
}

impl Touch {
    pub(super) fn is_empty(&self) -> bool {
        self.reads.is_empty() && self.writes.is_empty()
    }
    pub(super) fn add(&mut self, o: &Touch) {
        self.reads.extend(o.reads.iter().cloned());
        self.writes.extend(o.writes.iter().cloned());
    }
    /// A variable one of the two writes and the other uses.
    pub(super) fn clash(&self, o: &Touch) -> Option<Var> {
        let hit = |w: &BTreeSet<Pl>, t: &Touch| {
            let on = |p: &Pl| t.reads.iter().chain(&t.writes).any(|q| p.overlaps(q));
            w.iter().find(|p| on(p)).map(|p| p.var)
        };
        hit(&self.writes, o).or_else(|| hit(&o.writes, self))
    }
}

/// Resolve calls against the bindings on the current control-flow edge.
pub(super) struct Effects<'a> {
    b: &'a Bodies<'a>,
    vals: &'a BTreeMap<Var, Touch>,
}

impl<'a> Effects<'a> {
    pub(super) fn new(b: &'a Bodies<'a>, vals: &'a BTreeMap<Var, Touch>) -> Self {
        Self { b, vals }
    }

    /// Record only bindings whose closure values reach other storage.
    pub(super) fn bind(b: &Bodies, vals: &mut BTreeMap<Var, Touch>, v: Var, e: &Expr<Ty>) {
        let t = Effects::new(b, vals).value(e);
        if t.is_empty() {
            vals.remove(&v);
        } else {
            vals.insert(v, t);
        }
    }

    /// What the callee reaches in addition to its explicit arguments.
    pub(super) fn callee_touch(&self, t: Option<&Target<Ty>>, g: Option<&Expr<Ty>>) -> Touch {
        let mut touch = self.direct_touch(t);
        if let Some(g) = g {
            touch.add(&self.value(g));
        }
        touch
    }

    /// The variables calling the fn values `e` holds reaches: moving one while `e` lives
    /// leaves the call a moved-out value (E0607).
    pub(super) fn reach(&self, e: &Expr<Ty>) -> BTreeSet<Var> {
        let t = self.value(e);
        t.reads.iter().chain(&t.writes).map(|p| p.var).collect()
    }
    pub(super) fn value(&self, e: &Expr<Ty>) -> Touch {
        match &e.kind {
            EK::WalkBuild { each, .. } => self.value(each),
            EK::MakeClosure(xs) => match self.b.closure(&e.ty) {
                Some(k) => {
                    let caps: Vec<Option<Pl>> = (xs.iter())
                        .map(|x| named(x).first().and_then(|p| pl(self.b, p)))
                        .collect();
                    self.body_touch(&k, &caps, None, &mut BTreeSet::new())
                }
                None => Touch::default(),
            },
            EK::MakeStruct(xs) => xs.iter().fold(Touch::default(), |mut t, x| {
                t.add(&self.value(x));
                t
            }),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.value(x),
            EK::Copy(p) | EK::Move(p) | EK::Pass(p, ..) => {
                match root(self.b, p).and_then(|v| self.vals.get(&v)) {
                    Some(t) => t.clone(),
                    None => self.typed(&e.ty),
                }
            }
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..)
            | EK::AddrOf(_)
            | EK::Lent(_)
            | EK::Tag(_)
            | EK::Intr(..) => Touch::default(),
            EK::Call(..) | EK::CallValue(..) => self.typed(&e.ty),
        }
    }
    /// What the closures a value of `t` holds touch, as far as their types tell: top-level
    /// state, since a lambda's captured locals are its maker's.
    fn typed(&self, t: &Ty) -> Touch {
        t.fold_layout(Touch::default(), |t, visit| {
            if let Some(k) = self.b.closure(t) {
                self.body_touch(&k, &[], None, &mut BTreeSet::new())
            } else if let Ty::Fn(_, _, set) = t {
                let mut touch = Touch::default();
                let mut seen = BTreeSet::new();
                for key in self.b.members(set) {
                    touch.add(&self.body_touch(&key, &[], None, &mut seen));
                }
                touch
            } else if let Ty::Mut(t) = t {
                visit(t)
            } else if matches!(t, Ty::Struct(..)) {
                (self.b.parts(t).iter()).fold(Touch::default(), |mut a, t| {
                    a.add(&visit(t));
                    a
                })
            } else {
                Touch::default()
            }
        })
    }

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
    fn body_touch(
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
