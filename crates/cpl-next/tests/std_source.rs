//! A `cpl-next` reads the std it was built with, or the one `--std` names: run inside another
//! checkout, as a shared target dir's binary is, it refuses instead of reading the wrong std.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_cpl-next");

/// A checkout other than this one: its own `std/` and the file that marks a cp-lang root.
fn other_checkout() -> PathBuf {
    let root = std::env::temp_dir().join(format!("cpl-next-std-source-{}", std::process::id()));
    let marker = root.join("crates/cpl-next-decls/src/modules.rs");
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(&marker, "").unwrap();
    std::fs::create_dir_all(root.join("std")).unwrap();
    std::fs::write(root.join("p.cp"), "print(1 + 1)\n").unwrap();
    root
}

fn run_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn a_binary_run_in_another_checkout_refuses_rather_than_read_its_own_std() {
    let other = other_checkout();
    let o = run_in(&other, &["p.cp"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(2), "{err}");
    assert!(err.contains("built with the std at"), "{err}");
    let _ = std::fs::remove_dir_all(&other);
}

#[test]
fn std_names_the_std_wherever_it_runs() {
    let other = other_checkout();
    let std = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std");
    let o = run_in(&other, &["--std", std.to_str().unwrap(), "p.cp"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "2");
    let _ = std::fs::remove_dir_all(&other);
}

#[test]
fn its_own_checkout_reads_its_own_std() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = std::env::temp_dir().join(format!("cpl-next-std-own-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("p.cp");
    std::fs::write(&file, "print(3)\n").unwrap();
    let o = run_in(&root, &[file.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "3");
    let _ = std::fs::remove_dir_all(&dir);
}
