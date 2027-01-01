//! The bodies link took beyond the program's lowering, each the first time it was asked for:
//! the fns made of them, the domains they declare and what they give sets.
use crate::inputs::Summaries;
use crate::reach::Reached;
use crate::Inputs;
use cpl_ir::ir::{Func, FuncKey, Place};
use cpl_ir::prog::Program;
use cpl_ir::whole::Dom;
use cpl_ty::ty::{AddedId, BodyOf, DomId, FnId, FnRef, SetTy, Ty};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(crate) enum Body<'a> {
    Given(&'a Func<Ty>),
    Made(Arc<Reached>, usize),
}

impl std::ops::Deref for Body<'_> {
    type Target = Func<Ty>;
    fn deref(&self) -> &Func<Ty> {
        match self {
            Body::Given(f) => f,
            Body::Made(r, i) => &r.funcs[*i],
        }
    }
}

/// Each domain's lowered row, the program's and those of the bodies link took; the bodies link
/// made of what `bodies` gave; the keys it asked for; what it reached beyond the program's
/// lowering, in order; and each body group taken, by its key, which says what it gives sets.
#[derive(Default)]
pub(crate) struct Taken {
    pub(crate) domains: BTreeMap<DomId, Dom>,
    made: BTreeMap<FuncKey, (Arc<Reached>, usize)>,
    groups: BTreeMap<FuncKey, Arc<Reached>>,
    asked: BTreeSet<FuncKey>,
    pub(crate) reached: Vec<FuncKey>,
    /// Whether a body asked for is one the home lacks (`Reachable::lacks`).
    pub(crate) reads_job: bool,
}

const fn send_and_sync<T: Send + Sync>() {}
const _: () = {
    send_and_sync::<Taken>();
    send_and_sync::<Program>();
};

impl Taken {
    /// The generic IR of `k`, lowered with the program or made when link first asked for it.
    /// A body's domains come with it however it was lowered: by its key, the first time.
    pub(crate) fn body<'a>(&mut self, v: &Inputs<'a>, k: &FuncKey) -> Option<Body<'a>> {
        let fns = v.fns;
        let given = fns.generic(k);
        // A lambda is made with the body group it is written in.
        if let FuncKey::Lambda(l) = k {
            let g = group(l.owner, l.copy);
            if given.is_none() && self.ask(&g) {
                if let Some(r) = self.read(v, &g) {
                    self.take(v, &g, &r);
                }
            }
        }
        // A multitest case is lowered with main. Even when the fn is given,
        // its block-local domains come from that group, so their sizes must
        // be read inside the case, after it has initialized them.
        let owner = if *k == FuncKey::Case {
            &FuncKey::Main
        } else {
            k
        };
        if self.ask(owner) {
            if let Some(r) = self.read(v, owner) {
                self.take(v, owner, &r);
            }
        }
        if let Some(f) = given {
            return Some(Body::Given(f));
        }
        let made = self.made.get(k).map(|(r, i)| Body::Made(r.clone(), *i));
        self.reads_job |= made.is_none();
        made
    }

    /// Body `k` from the home, none where the home lacks it: a home without a top level lacks
    /// a body naming one of its values, as a copy checked by its key can.
    pub(crate) fn read(&mut self, v: &Inputs, k: &FuncKey) -> Option<Arc<Reached>> {
        let r = (!v.bodies.lacks(k)).then(|| v.bodies.body(k));
        let lacked = match &r {
            None | Some(None) => true,
            Some(Some(r)) => v.bodies.lacks(&FuncKey::Main) && names_top(r),
        };
        self.reads_job |= lacked;
        r.flatten().filter(|_| !lacked)
    }
    /// Whether `k` is asked for the first time.
    pub(crate) fn ask(&mut self, k: &FuncKey) -> bool {
        self.asked.insert(k.clone())
    }

    /// Takes body `k` as reached: its fns, where the program's lowering did not give them, and
    /// what it declares and gives sets.
    pub(crate) fn take(&mut self, v: &Inputs, k: &FuncKey, r: &Arc<Reached>) {
        if v.fns.generic(k).is_none() {
            self.make(r);
            self.reached.push(k.clone());
        }
        self.absorb(v, r);
        self.groups.insert(k.clone(), r.clone());
    }

    /// What body `k`'s own group says fn `f`'s body adds to its set `slot`: an instance's
    /// sets are its own body's, whatever else a job reaches.
    pub(crate) fn adds(&mut self, v: &Inputs, k: &FuncKey, f: FnId, slot: usize) -> Option<SetTy> {
        self.body(v, k);
        self.groups.get(k)?.adds.adds(f, slot)
    }

    /// The call and slot `AddedAt(c)` names, as the body `c` is in says.
    pub(crate) fn added_at(&mut self, v: &Inputs, c: AddedId) -> Option<(FnRef, usize)> {
        let k = group(c.owner, c.copy);
        self.body(v, &k);
        self.groups.get(&k)?.adds.added_at(c)
    }

    /// Keeps the fns a reached body made.
    pub(crate) fn make(&mut self, r: &Arc<Reached>) {
        for (i, f) in r.funcs.iter().enumerate() {
            self.made.insert(f.key.clone(), (r.clone(), i));
        }
    }

    /// Takes the domains a reached body declares, each with its rows.
    pub(crate) fn absorb(&mut self, v: &Inputs, r: &Reached) {
        for (i, dom) in &r.domains {
            if !self.domains.contains_key(i) {
                v.decls.add_dom(i);
            }
            self.domains.insert(i.clone(), dom.clone());
        }
    }
}

/// The key of the body group made in `owner`'s copy `copy`, which holds its lambdas and the
/// calls its sets name.
pub(crate) fn group(owner: BodyOf, copy: u64) -> FuncKey {
    match owner {
        BodyOf::Fn(g) if copy == 0 => FuncKey::Decl(g),
        BodyOf::Fn(g) => FuncKey::Ctx(g, copy),
        BodyOf::Top(_) => FuncKey::Main,
        BodyOf::Const(c) => FuncKey::Const(c),
    }
}

/// Whether `r`'s bodies read a value of the top level.
fn names_top(r: &Reached) -> bool {
    let mut named = false;
    for f in &r.funcs {
        cpl_ir::ir::visit_places(&mut f.body.clone(), &mut |p| {
            named |= matches!(
                p,
                Place::Global(_) | Place::Named(cpl_ir::whole::Named::Top(_))
            );
        });
    }
    named
}
