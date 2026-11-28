//! What link reads of the program as a whole beyond its fns and their set adds (`SetAdds`), which lowering hands on from
//! the checker so link reads no typed tree.
use crate::ty::*;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum VarRef {
    Local(LocalId),
    Global(GlobalId),
}

impl VarRef {
    /// The variable a scope holds by number `n`: a local in a fn, or at top level the `n`-th
    /// global the top level makes.
    pub fn scoped(top: bool, n: usize) -> VarRef {
        match top {
            true => VarRef::Global(GlobalId::Top(n as u32)),
            false => VarRef::Local(n),
        }
    }
    /// The number a scope holds this variable by, as `scoped` makes it: `None` for a global no
    /// scope holds.
    pub fn scope_id(self) -> Option<usize> {
        match self {
            VarRef::Local(l) => Some(l),
            VarRef::Global(GlobalId::Top(n)) => Some(n as usize),
            VarRef::Global(_) => None,
        }
    }
}

pub use crate::ty::{DomId, RangeId};

/// A global, named by what makes it rather than by the order the checker met it, so an edit to
/// one body leaves every other body's globals alone: what a `Place::Global` names.
/// A table kept per global.
pub type GlobalMap<T> = BTreeMap<GlobalId, T>;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum GlobalId {
    /// The `n`-th global the program's top level binds or makes, in program order.
    Top(u32),
    /// The slot of the program's top-level value `TopValueId` (R02.10.3).
    Value(u32),
    /// A library `const`, by its `ConstId`: one global however many bodies read it.
    Const(u32),
    /// The `lo` (`true`) or `len` end of the `n`-th result `domain C` (`Decls::fresh_doms`), kept
    /// in one static slot per declaration (R02.9.4).
    DomEnd(u32, bool),
}

/// One of the two run-time values a domain carries.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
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
}

/// The facts of the program as a whole that link reads beside its fns (contract 4).
#[derive(Clone, Debug, Default)]
pub struct Whole {
    pub domains: BTreeMap<DomId, Dom>,
    pub globals: BTreeMap<GlobalId, Global>,
    /// The fns written in the user's program: where event points report entering and leaving.
    pub program_fns: HashSet<FnId>,
    /// For a call of a trait's fn's `k`-th context copy, the copy of each impl's fn it runs
    /// (R09.1.3): `(k, impl fn)` to that fn's copy.
    pub ctx_impls: HashMap<(u32, FnId), u32>,
}

impl Whole {
    pub fn dom(&self, d: DomId) -> &Dom {
        &self.domains[&d]
    }
    pub fn global(&self, g: GlobalId) -> Option<&Global> {
        self.globals.get(&g)
    }
}
