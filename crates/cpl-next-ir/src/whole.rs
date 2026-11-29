//! What link reads of the program as a whole beyond its fns and their set adds (`SetAdds`), which lowering hands on from
//! the checker so link reads no typed tree.
use crate::ty::*;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum VarRef {
    Local(LocalId),
    Global(LocalId),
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

/// A global's name, and whether it is a top-level binding of the file rather than one inside
/// a block.
#[derive(Clone, Debug)]
pub struct Global {
    pub name: String,
    pub top: bool,
    /// Declared with `var`.
    pub mutable: bool,
    /// A temporary the compiler made, not a binding the program names.
    pub temp: bool,
}

/// The facts of the program as a whole that link reads beside its fns (contract 4).
#[derive(Clone, Debug, Default)]
pub struct Whole {
    /// By `DomId`, in the keys' order.
    pub domains: std::collections::BTreeMap<crate::ty::DomId, Dom>,
    /// By `GlobalId`.
    pub globals: Vec<Global>,
    /// For a call of a trait's fn's `k`-th context copy, the copy of each impl's fn it runs
    /// (R09.1.3): `(k, impl fn)` to that fn's copy.
    pub ctx_impls: HashMap<(u32, FnId), u32>,
    /// What checking answered of each top-level item, by its id.
    pub items: HashMap<crate::ids::ItemId, ItemChecked>,
}

/// `checked(ItemId)`: what checking one top-level item answers that later layers read by the
/// item's id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemChecked {
    /// Each struct the item declares (a variant's payload struct under its enum's item): its
    /// fields' checked types in declaration order, each `ConstArg::At` settled (decision 688).
    /// Link lays a struct out from these, not from its declaration.
    pub fields: std::collections::HashMap<StructId, Vec<Ty>>,
}

impl Whole {
    pub fn dom(&self, d: &DomId) -> &Dom {
        &self.domains[d]
    }
    pub fn global(&self, g: GlobalId) -> Option<&Global> {
        self.globals.get(g.0)
    }
}
