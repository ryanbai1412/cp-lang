//! What link has numbered so far: the instances, in the order they were asked for.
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
