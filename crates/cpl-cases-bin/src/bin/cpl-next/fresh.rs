//! Refuses to run a `cpl-next` that cargo built before its sources last changed, so a manual
//! run never judges an edit the binary does not have. Only cargo's own output is checked: a
//! frozen copy (`target/frozen/<id>/`) is meant to outlive edits made while it runs.
#[allow(dead_code)]
#[path = "../../../../cpl-cases/src/build_id.rs"]
mod build_id;

/// The crate this binary is built from, whose sources its identity hashes.
const HARNESS: &str = "cpl-cases-bin";

use std::path::Path;

/// Exits `EXIT_STALE` with what to run when this binary is `target/<profile>/cpl-next` and the checkout it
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
    let here = std::env::current_dir().ok().and_then(|d| checkout_of(&d));
    if let Some(here) = here.filter(|h| !same_dir(h, &root)) {
        eprintln!(
            "cpl-next: {} was built from {}, but you are in {}; run `cargo xtask run ARGS` here",
            exe.display(),
            root.display(),
            here.display()
        );
        crate::log::exit(cpl_next_ir::run::EXIT_STALE);
    }
    let Ok(built) = exe.metadata().and_then(|m| m.modified()) else {
        return;
    };
    let changed = |f: &Path| {
        f.metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t > built)
    };
    let Some(newer) = build_id::files_without(&root, HARNESS, &[])
        .into_iter()
        .find(|f| changed(f))
    else {
        return;
    };
    if build_id::of(&root, HARNESS) == env!("CPL_BUILD_ID") {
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
    crate::log::exit(cpl_next_ir::run::EXIT_STALE);
}

/// The cp-lang checkout `dir` is inside: the nearest ancestor holding `crates/cpl-cases-bin`.
fn checkout_of(dir: &Path) -> Option<std::path::PathBuf> {
    dir.ancestors()
        .find(|a| a.join("crates/cpl-cases-bin/Cargo.toml").is_file())
        .map(Path::to_path_buf)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    a.canonicalize()
        .ok()
        .is_some_and(|a| b.canonicalize().ok() == Some(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dir_inside_this_checkout_is_this_checkout() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let inside = root.join("std");
        assert!(checkout_of(&inside).is_some_and(|c| same_dir(&c, &root)));
    }

    #[test]
    fn a_dir_outside_any_checkout_is_none() {
        assert_eq!(checkout_of(Path::new("/")), None);
    }
}
