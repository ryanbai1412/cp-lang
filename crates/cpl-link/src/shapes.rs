//! The linked struct and sum types met so far, each with its parts.
use cpl_ir::prog::{parts, CTy};
use std::collections::{BTreeMap, BTreeSet};

/// Each struct type's fields and each sum type's payloads, as linked.
#[derive(Default)]
pub(crate) struct Shapes {
    pub(crate) structs: BTreeMap<CTy, Vec<CTy>>,
    pub(crate) sums: BTreeMap<CTy, Vec<CTy>>,
}

impl Shapes {
    pub(crate) fn parts(&self, t: &CTy) -> Vec<CTy> {
        parts(&self.structs, &self.sums, t)
    }
    /// Whether a value of type `t` holds a fn value, in itself or in any part.
    pub(crate) fn holds_fn(&self, t: &CTy, seen: &mut BTreeSet<CTy>) -> bool {
        match t {
            CTy::Fn(..) => true,
            CTy::Ref(e) | CTy::Lent(e) => self.holds_fn(e, seen),
            _ => seen.insert(t.clone()) && self.parts(t).iter().any(|p| self.holds_fn(p, seen)),
        }
    }
}
