//! `cargo xtask check` and `cargo xtask test`: the local fast gate (handbook/design/v2/09).
use crate::ws;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

pub fn main(root: &Path, _args: &[String]) -> bool {
    let start = Instant::now();
    let files = changed(root);
    let mut ok = step("arch", || crate::arch::check(root, None, true, false));
    let rs: Vec<&str> = (files.iter())
        .filter(|f| f.ends_with(".rs") && root.join(f).is_file())
        .map(String::as_str)
        .collect();
    if !rs.is_empty() {
        let mut args = vec!["--check", "--edition", "2021"];
        args.extend(rs.iter().copied());
        ok &= step("rustfmt", || crate::run(root, "rustfmt", &args));
    }
    let crates = affected(root, &files);
    if crates.is_empty() {
        eprintln!("check: no crate touched; tests skipped");
    } else {
        ok &= step("tests", || nextest(root, &crates));
    }
    eprintln!(
        "check: {} in {:.1}s",
        if ok { "ok" } else { "FAILED" },
        start.elapsed().as_secs_f64()
    );
    ok
}

pub fn test_main(root: &Path, args: &[String]) -> bool {
    let crates: BTreeSet<String> = if args.is_empty() {
        affected(root, &changed(root))
    } else {
        args.iter().cloned().collect()
    };
    if crates.is_empty() {
        eprintln!("test: no crate touched");
        return true;
    }
    nextest(root, &crates)
}

fn step(name: &str, f: impl FnOnce() -> bool) -> bool {
    let t = Instant::now();
    eprintln!("==> {name}");
    let ok = f();
    eprintln!(
        "<== {name}: {} ({:.1}s)",
        if ok { "ok" } else { "FAILED" },
        t.elapsed().as_secs_f64()
    );
    ok
}

/// `cpl-next`'s unit tests share one warm std per process (`tests::warm`), so they run under
/// `cargo test`, one process; nextest's process per test would check std once per test.
const WARM: &str = "cpl-next";

fn nextest(root: &Path, crates: &BTreeSet<String>) -> bool {
    let mut ok = true;
    if crates.contains(WARM) {
        let args = ["test", "-q", "-p", WARM, "--lib", "--", "--skip", "slow_"];
        ok &= crate::run(root, "cargo", &args);
    }
    let mut args = vec!["nextest", "run", "--profile", "fast", "--no-tests", "pass"];
    for c in crates {
        args.push("-p");
        args.push(c);
    }
    eprintln!(
        "tests: {}",
        crates.iter().cloned().collect::<Vec<_>>().join(" ")
    );
    ok && crate::run(root, "cargo", &args)
}

/// Files changed in the worktree, staged, untracked, or committed but not on origin/main.
pub fn changed(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let runs: [&[&str]; 3] = [
        &["diff", "--name-only", "HEAD"],
        &["ls-files", "--others", "--exclude-standard"],
        &["diff", "--name-only", "origin/main...HEAD"],
    ];
    for args in runs {
        if let Some(s) = crate::output(root, "git", args) {
            out.extend(s.lines().map(str::to_string));
        }
    }
    out
}

/// The crates whose code `files` touch, and every workspace crate that depends on them.
pub fn affected(root: &Path, files: &BTreeSet<String>) -> BTreeSet<String> {
    let crates = ws::crates(root);
    let mut dirs: BTreeMap<String, String> = BTreeMap::new();
    for c in crates.values() {
        let rel = c
            .dir
            .strip_prefix(root)
            .unwrap_or(&c.dir)
            .display()
            .to_string();
        dirs.insert(format!("{rel}/"), c.name.clone());
    }
    let mut hit = BTreeSet::new();
    for f in files {
        if f.starts_with("std/") || f.starts_with("spec/conformance/") {
            hit.insert("cpl-next".to_string());
        }
        if let Some((_, name)) = dirs.iter().find(|(d, _)| f.starts_with(d.as_str())) {
            hit.insert(name.clone());
        }
    }
    hit.remove("xtask");
    loop {
        let more: Vec<String> = (crates.values())
            .filter(|c| !hit.contains(&c.name) && c.name != "xtask")
            .filter(|c| c.deps.iter().chain(&c.dev_deps).any(|d| hit.contains(d)))
            .map(|c| c.name.clone())
            .collect();
        if more.is_empty() {
            return hit;
        }
        hit.extend(more);
    }
}
