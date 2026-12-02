//! A build's identity: one hash over every source a binary crate (`cpl-cases-bin`, `cpl-lsp`)
//! is built from, which its build script embeds and the runner recomputes from the checkout, so a run never drives a binary
//! built from other sources than the ones it judges. Std-only: cpl-cases-bin's build script
//! includes this file.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The crates `top` builds from, itself included: each `cpl-*` dependency, build dependency or
/// target dependency followed through its crate's `Cargo.toml`.
pub fn crates(root: &Path, top: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut todo = vec![top.to_string()];
    while let Some(c) = todo.pop() {
        if !found.insert(c.clone()) {
            continue;
        }
        let toml = std::fs::read_to_string(root.join("crates").join(&c).join("Cargo.toml"));
        let mut deps = false;
        for line in toml.unwrap_or_default().lines().map(str::trim) {
            if line.starts_with('[') {
                deps = line == "[dependencies]"
                    || line == "[build-dependencies]"
                    || line.starts_with("[target.") && line.ends_with(".dependencies]");
                continue;
            }
            let name = line.split(['.', ' ', '=']).next().unwrap_or("");
            if deps && name.starts_with("cpl-") && root.join("crates").join(name).is_dir() {
                todo.push(name.to_string());
            }
        }
    }
    found
}

/// The directories whose files a build reads: each crate's, and `std/`, which cpl-std embeds.
pub fn dirs(root: &Path, top: &str) -> Vec<PathBuf> {
    dirs_without(root, top, &[])
}

/// [`dirs`] without the crates named in `skip`.
pub fn dirs_without(root: &Path, top: &str, skip: &[&str]) -> Vec<PathBuf> {
    let crates = crates(root, top)
        .into_iter()
        .filter(|c| !skip.contains(&c.as_str()))
        .map(|c| root.join("crates").join(c));
    crates.chain([root.join("std")]).collect()
}

/// Every file a build reads but the crates named in `skip`, sorted: [`dirs`]' files outside
/// `tests/`, `benches/` and `target/`, and the workspace's `Cargo.toml` and `Cargo.lock`.
pub fn files_without(root: &Path, top: &str, skip: &[&str]) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let path = e.path();
            let skip = path
                .file_name()
                .is_some_and(|n| ["tests", "benches", "target"].contains(&&*n.to_string_lossy()));
            if path.is_dir() && !skip {
                walk(&path, out);
            } else if path.is_file() {
                out.push(path);
            }
        }
    }
    let mut out = vec![root.join("Cargo.toml"), root.join("Cargo.lock")];
    for d in dirs_without(root, top, skip) {
        walk(&d, &mut out);
    }
    out.sort();
    out
}

/// FNV-1a 64 over each of [`files_without`]' path below `root` and text, each ended by a NUL.
pub fn of(root: &Path, top: &str) -> String {
    of_without(root, top, &[])
}

/// [`of`] without the crates named in `skip`: the build a result that reads none of them
/// depends on.
pub fn of_without(root: &Path, top: &str, skip: &[&str]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for path in files_without(root, top, skip) {
        let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy();
        let text = std::fs::read(&path).unwrap_or_default();
        for b in name.bytes().chain([0]).chain(text).chain([0]) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}
