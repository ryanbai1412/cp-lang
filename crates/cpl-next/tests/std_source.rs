//! A `cpl-next` needs no checkout: it reads the std it carries wherever it runs, even inside
//! another checkout with its own `std/`, and a std directory only when `--std` names one.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_cpl-next");

/// A directory looking like another cp-lang checkout, whose `std/` holds only `probe`.
fn elsewhere(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cpl-next-std-{tag}-{}", std::process::id()));
    let marker = root.join("crates/cpl-next-decls/src/modules.rs");
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(&marker, "").unwrap();
    std::fs::create_dir_all(root.join("std")).unwrap();
    std::fs::write(root.join("std/probe.cp"), "pub fn probe() -> Int = 41\n").unwrap();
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
fn it_reads_the_std_it_carries_wherever_it_runs() {
    let dir = elsewhere("carried");
    std::fs::write(dir.join("p.cp"), "print([3, 1, 2].sorted())\n").unwrap();
    let o = run_in(&dir, &["p.cp"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "1 2 3");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_std_directory_is_read_only_when_named() {
    let dir = elsewhere("named");
    std::fs::write(
        dir.join("p.cp"),
        "use std.probe.{probe}\nprint(probe() + 1)\n",
    )
    .unwrap();
    let o = run_in(&dir, &["p.cp"]);
    assert!(!o.status.success(), "the cwd's std/ was read");
    let std = dir.join("../std-named");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std"),
        &std,
    );
    std::fs::copy(dir.join("std/probe.cp"), std.join("probe.cp")).unwrap();
    let o = run_in(&dir, &["--std", std.to_str().unwrap(), "p.cp"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "42");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&std);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        match p.is_dir() {
            true => copy_dir(&p, &q),
            false => drop(std::fs::copy(&p, &q).unwrap()),
        }
    }
}
