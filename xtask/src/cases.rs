//! `cargo xtask cases [--changed|--focused|--unbuilt] [--cxx] [--check|--bless] [PART..]`: the hot loop's
//! conformance run; `--focused` is the pinned corpus, failing over its budget.
//! `--diff [--all] [--limit N]` triages the last run's worse rows by cause instead, and
//! `--causes` lists the causes (`cpl_cases::triage`).
//! It builds `cpl-harness`, freezes a copy under `target/frozen/<build id>/` and runs the cases
//! through that copy, so edits and rebuilds during the run never change what it judges; the
//! runner refuses a binary whose build id is not the checkout's. Front end and engines only
//! unless `--cxx` (the C++ corpus is CI's: its g++ builds are most of a run's time).
use std::path::{Path, PathBuf};

pub fn main(root: &Path, args: &[String]) -> bool {
    if args.iter().any(|a| a == "--diff" || a == "--causes") {
        let sub = if args.iter().any(|a| a == "--causes") {
            "causes"
        } else {
            "diff"
        };
        let mut cmd = vec![
            "run",
            "-q",
            "-p",
            "cpl-cases",
            "--bin",
            "cpl-cases",
            "--",
            sub,
        ];
        cmd.extend(
            args.iter()
                .map(String::as_str)
                .filter(|a| !matches!(*a, "--diff" | "--causes")),
        );
        return crate::run(root, "cargo", &cmd);
    }
    run(root, args, true)
}

/// Standalone runs yield to edits. The commit gate itself is on the edit path.
pub fn run(root: &Path, args: &[String], background: bool) -> bool {
    let build = [
        "build",
        "-q",
        "-p",
        "cpl-cases-bin",
        "--bin",
        "cpl-harness",
        "--message-format=json",
    ];
    let Some(json) = crate::output(root, "cargo", &build) else {
        eprintln!("cases: build failed");
        return false;
    };
    let Some(bin) = freeze(root, &json) else {
        return false;
    };
    let bin = bin.to_string_lossy().into_owned();
    let mut cmd = vec![
        "run",
        "-q",
        "-p",
        "cpl-cases",
        "--bin",
        "cpl-cases",
        "--",
        "--bin",
        &bin,
    ];
    cmd.extend(args.iter().map(String::as_str));
    if background {
        cmd.splice(..0, ["-n", "19", "cargo"]);
        crate::run(root, "nice", &cmd)
    } else {
        crate::run(root, "cargo", &cmd)
    }
}

/// How many frozen builds stay: a background run still spawns workers from its own.
const KEPT: usize = 4;

/// The `cpl-harness` cargo built (named in its `json` messages), copied to
/// `target/frozen/<build id>/cpl-harness` unless a copy is there already.
pub fn freeze(root: &Path, json: &str) -> Option<PathBuf> {
    freeze_in(root, json, &root.join("target/frozen"))
}

/// Keep release measurements separate: the build id covers sources, not the Cargo profile.
pub fn freeze_in(root: &Path, json: &str, frozen: &Path) -> Option<PathBuf> {
    let Some(built) = crate::full::executable(json, "cpl-harness") else {
        eprintln!("cases: cargo named no `cpl-harness` binary");
        return None;
    };
    let id = crate::output(root, &built, &["--build-id"])?;
    let dir = frozen.join(id.trim());
    let bin = dir.join("cpl-harness");
    // A build id names the sources the build script hashed; a link after it from other sources
    // (a tree edited during the build) must not hide behind the copy already there.
    let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if !bin.exists() || mtime(Path::new(&built)) > mtime(&bin) {
        let part = dir.join(format!("cpl-harness.{}.part", std::process::id()));
        let copied = std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::copy(&built, &part))
            .and_then(|_| std::fs::rename(&part, &bin));
        if let Err(e) = copied {
            eprintln!("cases: freeze {}: {e}", bin.display());
            return None;
        }
    }
    let _ = crate::artifact::write(dir.join("used"), "");
    let mut old: Vec<(std::time::SystemTime, PathBuf)> = (crate::ws::listed(frozen).into_iter())
        .filter_map(|p| Some((p.join("used").metadata().ok()?.modified().ok()?, p)))
        .collect();
    old.sort();
    old.reverse();
    for (_, d) in old.into_iter().skip(KEPT) {
        let _ = std::fs::remove_dir_all(d);
    }
    eprintln!("cases: build {} ({})", id.trim(), bin.display());
    Some(bin)
}
