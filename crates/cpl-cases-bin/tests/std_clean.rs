//! Check `std.clean`: std checks on the new pipeline with zero diagnostics, in every module.

use cpl_driver::facade::{Session, Snapshot, World};
use std::path::Path;

#[test]
fn std_checks_with_no_diagnostics() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std");
    let std = Snapshot::new(World::Closed).with_std_dir(&dir);
    let dirty: Vec<String> = (Session::open(std).std_unchecked().into_iter())
        .flat_map(|(m, ds)| ds.into_iter().map(move |d| format!("{m}: {d}")))
        .collect();
    assert!(
        dirty.is_empty(),
        "std has diagnostics:\n{}",
        dirty.join("\n")
    );
}
