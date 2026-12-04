//! The bodies link took beyond the program's lowering, each the first time it was asked for:
//! the fns made of them, the domains they declare and what they give sets.
use crate::reach::{join_adds, Reach, Reached};
use crate::Inputs;
use cpl_ir::ir::{Func, FuncKey};
use cpl_ir::prog::Program;
use cpl_ir::whole::Dom;
use cpl_ty::ty::{DomId, SetAdds, Ty};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub(crate) enum Body<'a> {
    Given(&'a Func<Ty>),
    Made(Arc<Func<Ty>>),
}

impl std::ops::Deref for Body<'_> {
    type Target = Func<Ty>;
    fn deref(&self) -> &Func<Ty> {
        match self {
            Body::Given(f) => f,
            Body::Made(f) => f,
        }
    }
}

/// Each domain's lowered row, the program's and those of the bodies link took; the bodies link
/// made of what `bodies` gave; the keys it asked for; what it reached beyond the program's
/// lowering, in order; and what every body taken gives sets: the top level's, then each body's.
#[derive(Default)]
pub(crate) struct Taken {
    pub(crate) domains: BTreeMap<DomId, Dom>,
    made: HashMap<FuncKey, Arc<Func<Ty>>>,
    asked: HashSet<FuncKey>,
    pub(crate) reached: Vec<Reach>,
    pub(crate) adds: SetAdds,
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
        if self.ask(k) {
            if let Some(r) = v.bodies.body(k) {
                self.take(v, k, &r);
            }
        }
        if let Some(f) = given {
            return Some(Body::Given(f));
        }
        self.made.get(k).map(|f| Body::Made(f.clone()))
    }

    /// Whether `k` is asked for the first time.
    pub(crate) fn ask(&mut self, k: &FuncKey) -> bool {
        self.asked.insert(k.clone())
    }

    /// Takes body `k` as reached: its fns, where the program's lowering did not give them, and
    /// what it declares and gives sets.
    pub(crate) fn take(&mut self, v: &Inputs, k: &FuncKey, r: &Reached) {
        if v.fns.generic(k).is_none() {
            self.make(r);
            self.reached.push(Reach::Body(k.clone()));
        }
        self.absorb(v, r);
    }

    /// Keeps the fns a reached body made.
    pub(crate) fn make(&mut self, r: &Reached) {
        for f in &r.funcs {
            self.made.insert(f.key.clone(), Arc::new(f.clone()));
        }
    }

    /// Takes the domains a reached body declares, each with its rows, and what it gives sets.
    pub(crate) fn absorb(&mut self, v: &Inputs, r: &Reached) {
        for (i, dom) in &r.domains {
            if !self.domains.contains_key(i) {
                v.decls.add_dom(i);
            }
            self.domains.insert(i.clone(), dom.clone());
        }
        join_adds(&mut self.adds, &r.adds);
    }
}
