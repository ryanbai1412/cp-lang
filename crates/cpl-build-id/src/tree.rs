//! The sources a build reads, listed from a checkout. Std-only: `cpl-build-id`'s build script
//! hashes them into `BUILD_ID`, and the case runner (`cpl-cases`) and `cargo xtask arch` include
//! this file by path, so a compiler edit, which changes `BUILD_ID`, rebuilds neither.
use std::collections::BTreeSet;
use std::hash::Hasher;
use std::path::{Path, PathBuf};

/// The files outside every crate's directory and `std/` that a crate `include_*`s, hashed with
/// its sources; `cargo xtask arch` fails an answer crate's include of any other
/// (std-artifact.md §8).
pub const INCLUDED: [&str; 2] = [
    "spec/conformance/core-13/build-warns-near-size-limit.cp",
    "spec/lib/inventory.md",
];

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

/// Whether a build reads `std/` as code: a binary that embeds std's text is stale when it
/// changes, but `BUILD_ID` leaves it out, since std's text is an input to the compiler.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Std {
    With,
    Without,
}

/// The paths whose files a build reads: each crate's directory, [`INCLUDED`] and, `With` std,
/// `std/`.
pub fn dirs(root: &Path, top: &str, std: Std) -> Vec<PathBuf> {
    let crates = crates(root, top).into_iter();
    let crates = crates.map(|c| root.join("crates").join(c));
    let included = INCLUDED.iter().map(|f| root.join(f));
    let std = (std == Std::With).then(|| root.join("std"));
    crates.chain(included).chain(std).collect()
}

/// Every file a build reads but the crates named in `skip`, sorted: [`dirs`]' files outside
/// `tests/`, `benches/` and `target/`.
pub fn files(root: &Path, top: &str, skip: &[&str], std: Std) -> Vec<PathBuf> {
    let skipped = |d: &Path| skip.iter().any(|s| d == root.join("crates").join(s));
    let mut out = Vec::new();
    for d in dirs(root, top, std).iter().filter(|d| !skipped(d)) {
        walk(d, &mut out);
    }
    out.sort();
    out
}

// Sorted by its caller, so the file system's order reaches no hash.
#[allow(clippy::disallowed_methods)]
fn walk(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        return out.push(path.to_path_buf());
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let skip = name.is_some_and(|n| ["tests", "benches", "target"].contains(&n.as_str()));
        if !(path.is_dir() && skip) {
            walk(&path, out);
        }
    }
}

/// Writes each of `files`' path below `root` and bytes into `h`, each ended by a NUL; a missing
/// file writes its path and no bytes.
pub fn feed(root: &Path, files: &[PathBuf], h: &mut impl Hasher) {
    for path in files {
        let name = path.strip_prefix(root).unwrap_or(path).to_string_lossy();
        let text = std::fs::read(path).unwrap_or_default();
        h.write(name.as_bytes());
        h.write(&[0]);
        h.write(&text);
        h.write(&[0]);
    }
}

/// A checkout's sources for the binary crate `top`, std included: the hash the case runner
/// compares a binary's embedded id with (`cpl-harness --build-id`), so it never drives a binary
/// built from other sources than the ones it judges.
pub fn of(root: &Path, top: &str) -> String {
    of_without(root, top, &[])
}

/// [`of`] without the crates named in `skip`: the build a result that reads none of them
/// depends on. FNV-1a 64 over the workspace's `Cargo.toml` and `Cargo.lock` and [`files`].
pub fn of_without(root: &Path, top: &str, skip: &[&str]) -> String {
    let mut all = vec![root.join("Cargo.toml"), root.join("Cargo.lock")];
    all.extend(files(root, top, skip, Std::With));
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    feed(root, &all, &mut h);
    format!("{:016x}", h.0)
}

struct Fnv(u64);

impl Hasher for Fnv {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn finish(&self) -> u64 {
        self.0
    }
}
