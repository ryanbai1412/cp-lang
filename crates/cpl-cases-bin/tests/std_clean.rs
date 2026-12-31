//! Check `std.clean`: std checks on the new pipeline with zero diagnostics, in every module.

use cpl_api::{Config, StdSource, Workspace};
use cpl_base::tool::World;
use std::path::Path;

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[test]
fn std_checks_with_no_diagnostics() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std");
    let std = Workspace::new(
        Config::new(World::Closed),
        StdSource::Dir(dir.to_path_buf()),
    );
    let dirty: Vec<String> = (std.snapshot().std_unchecked().unwrap().into_iter())
        .flat_map(|(m, ds)| ds.into_iter().map(move |d| format!("{m}: {d}")))
        .collect();
    assert!(
        dirty.is_empty(),
        "std has diagnostics:\n{}",
        dirty.join("\n")
    );
}
