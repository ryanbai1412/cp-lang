//! What link reads of the program as a whole beyond its fns and their set adds (`SetAdds`), which lowering hands on from
//! the checker so link reads no typed tree.
use crate::ty::*;

pub use crate::ty::{Named, VarRef};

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
#[derive(Clone, Debug, PartialEq)]
pub struct Dom {
    pub name: String,
    /// The declared size when both ends are literals. Other sizes live in `len`.
    pub count: Option<i64>,
    /// A literal lower end. Other starts live in `lo`.
    pub start: Option<i64>,
    pub len: VarRef,
    pub lo: VarRef,
    /// The frame declaring these locals, including a lifted lambda. Globals have no owner.
    pub owner: Option<crate::ir::FuncKey>,
    /// It is declared by a count alone, so `io.base` shifts it (R10.2.2).
    pub counted: bool,
    /// The traits its impl rows are of, `Domain` and `Ordered` (S11): what link reads for it.
    pub impls: Vec<TraitId>,
}

impl Dom {
    /// A context or lending copy retains its declaration's local numbering.
    pub fn declared_in(&self, key: &crate::ir::FuncKey) -> bool {
        match &self.owner {
            Some(crate::ir::FuncKey::Decl(g)) => key.decl() == Some(*g),
            Some(owner) => owner == key,
            None => false,
        }
    }
}
