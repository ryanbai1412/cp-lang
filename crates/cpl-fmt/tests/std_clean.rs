//! std is the code most read and copied: every module is what `cpl fmt`
//! makes of it.

use std::path::Path;

#[test]
fn every_std_module_is_formatted() {
    let std = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std");
    let mut modules: Vec<_> = (std::fs::read_dir(&std).unwrap().flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "cp"))
        .collect();
    modules.sort();
    assert!(
        modules.len() > 50,
        "found only {} std modules",
        modules.len()
    );
    let unformatted: Vec<_> = (modules.iter())
        .filter(|p| !cpl_fmt::is_formatted(&std::fs::read_to_string(p).unwrap()))
        .map(|p| format!("std/{}", p.file_name().unwrap().to_string_lossy()))
        .collect();
    assert!(
        unformatted.is_empty(),
        "{} std modules differ from `cpl fmt` (run `cpl fmt` on them):\n{}",
        unformatted.len(),
        unformatted.join("\n")
    );
}
