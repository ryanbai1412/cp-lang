//! Cycle detection for trait obligations.
use super::*;

/// Each proof starts with an empty path. A repeated obligation on the same
/// branch cannot prove itself (R08.1.9). Sibling candidates can still prove it.
/// Selecting a head and checking its bounds are distinct obligations.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Select,
    Prove,
    Derive,
}

#[derive(Default)]
pub(in crate::decls) struct SearchPath {
    active: Vec<(Step, Ty, TraitRef)>,
    pub(super) cyclic: bool,
}

impl SearchPath {
    pub(super) fn visit<T: Default>(
        &mut self,
        step: Step,
        ty: &Ty,
        tr: &TraitRef,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if self
            .active
            .iter()
            .any(|(s, t, r)| *s == step && t == ty && r == tr)
        {
            self.cyclic = true;
            return T::default();
        }
        self.active.push((step, ty.clone(), tr.clone()));
        let result = f(self);
        self.active.pop();
        result
    }
}

/// Only trait identities matter here. A cycle can keep changing the
/// arguments of a supertrait without introducing a new trait.
pub(in crate::decls) fn implies(d: &dyn Items, t: TraitId, wanted: TraitId) -> bool {
    if t == wanted {
        return true;
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut pending = vec![t];
    while let Some(tr) = pending.pop() {
        if tr == wanted {
            return true;
        }
        if seen.insert(tr.0) {
            pending.extend(d.t(tr).supers.iter().map(|r| r.tr));
        }
    }
    false
}
