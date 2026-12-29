//! What link has numbered so far: the instances, in the order they were asked for, and the
//! context copies made for the instances asked by bodies.
use cpl_ir::ir::FuncKey;
use cpl_ir::prog::{CTy, InstKey};
use cpl_ty::ty::{FnId, Ty};
use std::collections::BTreeMap;

/// Every instance by number and by key; every call and instance ask made, for where each
/// instance is said to be reached ([`crate::via`]); and the trace role's instance for each
/// type an event shows (`Program::shown`).
#[derive(Default)]
pub(crate) struct Instances {
    pub(crate) keys: Vec<InstKey>,
    pub(crate) index: BTreeMap<InstKey, usize>,
    pub(crate) calls: Vec<crate::via::Call>,
    pub(crate) asks: Vec<crate::via::Ask>,
    pub(crate) shown: BTreeMap<CTy, InstKey>,
}

/// Each instance copy made, by its key: its fn and type arguments; each instance asked, with
/// the instance whose body asked for it: the chain a growth is said along; and each ask's copy.
#[derive(Default)]
pub(crate) struct Copies {
    pub(crate) made_by: BTreeMap<FuncKey, (FnId, Vec<Ty>)>,
    pub(crate) asker: std::collections::HashMap<(FnId, Vec<Ty>), (FnId, Vec<Ty>)>,
    pub(crate) asked: std::collections::HashMap<(FnId, Vec<Ty>), Option<u64>>,
}
