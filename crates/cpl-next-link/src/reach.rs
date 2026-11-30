//! What link reaches beyond the program's own lowering, each body answered by its key.

use cpl_next_ir::ir::{Func, FuncKey, GlobalDecl};
use cpl_next_ir::ty::{DomId, FnId, SetAdds, SetTy, Ty};
use cpl_next_ir::whole::Dom;
use std::collections::HashMap;
use std::sync::Arc;

/// One body group as link reaches it: its fns, each marked lent where it lends (the body
/// and the lambdas it makes), the domains it declares, lowered, and what it gives sets.
#[derive(Clone, Debug, Default)]
pub struct Reached {
    pub funcs: Vec<Func<Ty>>,
    pub domains: Vec<(DomId, Dom)>,
    pub adds: SetAdds,
    /// The top level's globals, by `GlobalId`: each one's type and its binding's facts. Empty
    /// for any other body, whose locals are its fn's.
    pub globals: Vec<GlobalDecl<Ty>>,
}

/// The instances an instance was reached through, outermost first (R08.2.10).
pub type Chain = Vec<(FnId, Vec<Ty>)>;

/// The bodies link reaches beyond the program's own lowering, each one answer by its key
/// that link asks for once. Nothing is said or kept here: what a reached body says is its
/// answer's, read by the key link returns it under ([`Reach`]).
pub trait Reachable {
    /// The body `k` names: a declared fn, a context copy or a library const.
    fn body(&self, k: &FuncKey) -> Option<Arc<Reached>>;
    /// The instance of `g`, a fn walking a type parameter's fields (R08.2.13), at `targs`,
    /// reached through `chain`: its copy and that copy's body, or `None` where `g` is not
    /// checked per instance or its instance grows.
    fn instance(
        &self,
        g: FnId,
        targs: &[Ty],
        chain: &[(FnId, Vec<Ty>)],
    ) -> Option<(u64, Arc<Reached>)>;
    /// The copy of impl fn `g` that a trait fn's context `copy` runs (R09.1.3), or `None`
    /// where `g` runs as declared.
    fn impl_copy(&self, copy: &FuncKey, g: FnId) -> Option<FuncKey>;
}

/// What link reached beyond the program's own lowering, in the order it first asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    Body(FuncKey),
    Instance(FnId, Vec<Ty>, Chain),
}

/// No body beyond the program's own lowering.
pub struct NoBodies;

impl Reachable for NoBodies {
    fn body(&self, _: &FuncKey) -> Option<Arc<Reached>> {
        None
    }
    fn instance(&self, _: FnId, _: &[Ty], _: &[(FnId, Vec<Ty>)]) -> Option<(u64, Arc<Reached>)> {
        None
    }
    fn impl_copy(&self, _: &FuncKey, _: FnId) -> Option<FuncKey> {
        None
    }
}

/// `a`'s adds joined into `all`: a closed set takes the members of each that reaches it.
pub fn join_adds(all: &mut SetAdds, a: &SetAdds) {
    fn join<K: std::hash::Hash + Eq + Clone>(all: &mut HashMap<K, SetTy>, k: &K, s: &SetTy) {
        match (all.get_mut(k), s) {
            (Some(SetTy::Closed(ms)), SetTy::Closed(more)) => ms.extend(more.iter().cloned()),
            (Some(_), _) => {}
            (None, _) => {
                all.insert(k.clone(), s.clone());
            }
        }
    }
    a.params
        .iter()
        .for_each(|(k, s)| join(&mut all.params, k, s));
    a.globals
        .iter()
        .for_each(|(k, s)| join(&mut all.globals, k, s));
    all.calls
        .extend(a.calls.iter().map(|(k, c)| (*k, c.clone())));
}
