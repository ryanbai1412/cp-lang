//! Refuses to run a `cpl-dev` built from other sources than its checkout now holds, so a
//! manual run never judges an edit the binary does not have: cargo's output and any copy of
//! it. Only a frozen copy (`target/frozen/<id>/`) runs on, since it is meant to outlive edits
//! made while it runs, and its id names the build in every record it writes.
#[allow(dead_code)]
#[path = "../../../../cpl-cases/src/build_id.rs"]
mod build_id;

/// The crate this binary is built from, whose sources its identity hashes.
const HARNESS: &str = "cpl-cases-bin";

use std::path::Path;

/// Exits `EXIT_STALE` with what to run when the checkout this binary was built from now holds
/// other sources. Cargo's own output (`target/<profile>/`) skips hashing while no source is
/// newer than it; a copy's time says nothing, so a copy always hashes.
pub fn refuse_if_stale() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if frozen(&exe) {
        return;
    }
    let profile = exe.parent().and_then(|p| p.file_name());
    let cargo_out = profile.is_some_and(|n| n == "debug" || n == "release");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let here = std::env::current_dir().ok().and_then(|d| checkout_of(&d));
    if let Some(here) = here.filter(|h| !same_dir(h, &root)) {
        eprintln!(
            "cpl-dev: {} was built from {}, but you are in {}; run `cargo xtask run ARGS` here",
            exe.display(),
            root.display(),
            here.display()
        );
        crate::log::exit(cpl_ir::run::EXIT_STALE);
    }
    let built = exe.metadata().and_then(|m| m.modified()).ok();
    // A test module is not in the binary, so editing one leaves it current.
    let test = |f: &Path| {
        f.file_name().is_some_and(|n| n == "tests.rs")
            || f.components().any(|c| c.as_os_str() == "tests")
    };
    let changed = |f: &Path| {
        if cargo_out && test(f) {
            return false;
        }
        let modified = f.metadata().and_then(|m| m.modified()).ok();
        !cargo_out || matches!((modified, built), (Some(t), Some(b)) if t > b)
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
    let newer = match cargo_out {
        true => newer
            .strip_prefix(&root)
            .unwrap_or(&newer)
            .display()
            .to_string(),
        false => "the sources it was built from".into(),
    };
    eprintln!(
        "cpl-dev: {} is older than {newer}; run `cargo xtask run ARGS` (or `cargo build -p \
         cpl-cases-bin`) so it has your edits",
        exe.display()
    );
    crate::log::exit(cpl_ir::run::EXIT_STALE);
}

/// Whether `exe` is a frozen copy: `target/frozen/<id>/cpl-dev`.
fn frozen(exe: &Path) -> bool {
    let up = |n: usize| exe.ancestors().nth(n).and_then(Path::file_name);
    up(2).is_some_and(|n| n == "frozen") && up(3).is_some_and(|n| n == "target")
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
    fn only_a_copy_under_target_frozen_is_frozen() {
        assert!(frozen(Path::new("/r/target/frozen/ab12/cpl-dev")));
        assert!(!frozen(Path::new("/r/target/debug/cpl-dev")));
        assert!(!frozen(Path::new("/tmp/frozen/x/cpl-dev")));
        assert!(!frozen(Path::new("/tmp/cpl-dev")));
    }

    #[test]
    fn a_dir_outside_any_checkout_is_none() {
        assert_eq!(checkout_of(Path::new("/")), None);
    }
}
