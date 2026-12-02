//! Refuses to run a `cpl-next` that cargo built before its sources last changed, so a manual
//! run never judges an edit the binary does not have. Only cargo's own output is checked: a
//! frozen copy (`target/frozen/<id>/`) is meant to outlive edits made while it runs.
#[allow(dead_code)]
#[path = "../../../../cpl-cases/src/build_id.rs"]
mod build_id;

use std::path::Path;

/// Exits 2 with what to run when this binary is `target/<profile>/cpl-next` and the checkout it
/// was built from now holds other sources. A newer file whose text is unchanged is not stale.
pub fn refuse_if_stale() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let profile = exe.parent().and_then(|p| p.file_name());
    if !profile.is_some_and(|n| n == "debug" || n == "release") {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(built) = exe.metadata().and_then(|m| m.modified()) else {
        return;
    };
    let changed = |f: &Path| {
        f.metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t > built)
    };
    let Some(newer) = build_id::files(&root).into_iter().find(|f| changed(f)) else {
        return;
    };
    if build_id::of(&root) == env!("CPL_BUILD_ID") {
        return;
    }
    let newer = newer
        .strip_prefix(&root)
        .unwrap_or(&newer)
        .display()
        .to_string();
    eprintln!(
        "cpl-next: {} is older than {newer}; run `cargo xtask run ARGS` (or `cargo build -p \
         cpl-cases-bin`) so it has your edits",
        exe.display()
    );
    std::process::exit(2);
}
