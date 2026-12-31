//! What link has numbered so far: the instances, in the order they were asked for.
use crate::Making;
use cpl_ir::ir::Func;
use cpl_ir::prog::{CTy, InstKey};
use std::collections::BTreeMap;

/// Every instance by number and by key, and the trace role's instance for each type an event
/// shows (`Program::shown`).
#[derive(Default)]
pub(crate) struct Instances {
    pub(crate) keys: Vec<InstKey>,
    pub(crate) index: BTreeMap<InstKey, usize>,
    pub(crate) shown: BTreeMap<CTy, InstKey>,
}

/// One instance as its key alone makes it, with no job: its body calls `callees[i]` as
/// `Target::Inst(i)` and reads const `consts[c]` as the global after the top level's `c`th.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Instance {
    pub(crate) func: Func<CTy>,
    pub(crate) callees: Vec<InstKey>,
    pub(crate) consts: Vec<cpl_base::ids::ItemNo>,
    /// The top level's globals it was made with, numbered before its consts.
    pub(crate) top: usize,
}

impl Making {
    /// Instance `k`'s number in the instance being made.
    pub(crate) fn callee(&mut self, k: InstKey) -> usize {
        if let Some(i) = self.callee_at.get(&k) {
            return *i;
        }
        self.callee_at.insert(k.clone(), self.callees.len());
        self.callees.push(k);
        self.callees.len() - 1
    }
    /// The instances named since the last take, in the order first named.
    pub(crate) fn take_callees(&mut self) -> Vec<InstKey> {
        self.callee_at.clear();
        std::mem::take(&mut self.callees)
    }
}
