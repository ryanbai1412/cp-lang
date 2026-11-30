//! What link reads of the program as a whole beyond its fns and their set adds (`SetAdds`), which lowering hands on from
//! the checker so link reads no typed tree.
use crate::ty::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum VarRef {
    Local(LocalId),
    Global(LocalId),
    /// A library `const`, by its item: link gives it a global when an instance reads it.
    Const(crate::ids::ItemNo),
}

pub use crate::ty::DomId;

/// A global's place in `Whole::globals`: what a `Place::Global` names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct GlobalId(pub usize);

/// One of the two run-time values a domain carries.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum DomValue {
    /// Its size.
    Len(DomId),
    /// The integer of its first position.
    Lo(DomId),
}

/// A domain: the variables that hold its size and the integer of its first position.
#[derive(Clone, Debug)]
pub struct Dom {
    pub name: String,
    pub len: VarRef,
    pub lo: VarRef,
    /// The fn it is declared in; `None` at top level.
    pub owner: Option<FnId>,
    /// It is declared by a count alone, so `io.base` shifts it (R10.2.2).
    pub counted: bool,
    /// The traits its impl rows are of, `Domain` and `Ordered` (S11): what link reads for it.
    pub impls: Vec<TraitId>,
}

/// The facts of the program as a whole that link reads beside its fns (contract 4).
#[derive(Clone, Debug, Default)]
pub struct Whole {
    /// By `DomId`, in the keys' order.
    pub domains: std::collections::BTreeMap<crate::ty::DomId, Dom>,
}

impl Whole {
    pub fn dom(&self, d: &DomId) -> &Dom {
        &self.domains[d]
    }
}
