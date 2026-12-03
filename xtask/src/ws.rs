//! The workspace as the architecture check sees it: each crate's name, directory and
//! workspace dependencies, read from its Cargo.toml.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub struct Crate {
    pub name: String,
    pub dir: PathBuf,
    /// Workspace crates among its normal dependencies (any target).
    pub deps: BTreeSet<String>,
    /// Workspace crates among its dev- and build-dependencies.
    pub dev_deps: BTreeSet<String>,
}

pub fn crates(root: &Path) -> BTreeMap<String, Crate> {
    let mut dirs = listed(&root.join("crates"));
    dirs.push(root.join("xtask"));
    let mut raw = Vec::new();
    for dir in dirs {
        let Ok(text) = std::fs::read_to_string(dir.join("Cargo.toml")) else {
            continue;
        };
        raw.push((dir, text));
    }
    let names: BTreeSet<String> = raw.iter().filter_map(|(_, t)| package_name(t)).collect();
    let mut out = BTreeMap::new();
    for (dir, text) in raw {
        let Some(name) = package_name(&text) else {
            continue;
        };
        let (deps, dev_deps) = dependencies(&text, &names);
        out.insert(
            name.clone(),
            Crate {
                name,
                dir,
                deps,
                dev_deps,
            },
        );
    }
    out
}

fn package_name(text: &str) -> Option<String> {
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package {
            if let Some(v) = line.strip_prefix("name") {
                let v = v.trim_start().strip_prefix('=')?.trim();
                return Some(v.trim_matches('"').to_string());
            }
        }
    }
    None
}

fn dependencies(text: &str, names: &BTreeSet<String>) -> (BTreeSet<String>, BTreeSet<String>) {
    #[derive(PartialEq)]
    enum Sec {
        Normal,
        Dev,
        Other,
    }
    let mut sec = Sec::Other;
    let (mut deps, mut dev) = (BTreeSet::new(), BTreeSet::new());
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            let h = line.trim_matches(|c| c == '[' || c == ']');
            sec = if h == "dependencies"
                || (h.starts_with("target.") && h.ends_with(".dependencies"))
            {
                Sec::Normal
            } else if h.ends_with("dev-dependencies") || h.ends_with("build-dependencies") {
                Sec::Dev
            } else {
                Sec::Other
            };
            continue;
        }
        if sec == Sec::Other || line.starts_with('#') {
            continue;
        }
        let key: String = line
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if names.contains(&key) {
            if sec == Sec::Normal {
                deps.insert(key);
            } else {
                dev.insert(key);
            }
        }
    }
    (deps, dev)
}

/// The `.rs` files under `dir/src`, sorted.
pub fn sources(dir: &Path) -> Vec<PathBuf> {
    tree(&dir.join("src"), "rs", &[])
}

/// A crate's integration tests: the Rust files under its `tests/`.
pub fn integration_tests(dir: &Path) -> Vec<PathBuf> {
    tree(&dir.join("tests"), "rs", &[])
}

/// The entries of `dir`, sorted: the one place xtask lists a directory, so nothing it writes
/// or says depends on the order the file system returns them (check derived.idempotent).
#[allow(clippy::disallowed_methods)]
pub fn listed(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = (std::fs::read_dir(dir).into_iter().flatten().flatten())
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// The files under `dir` with extension `ext` (any when empty), sorted, not looking in a
/// `target`, `__pycache__` or `skip` directory.
pub fn tree(dir: &Path, ext: &str, skip: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in listed(dir) {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if !matches!(name, "target" | "__pycache__") && !skip.contains(&name) {
                out.extend(tree(&p, ext, skip));
            }
        } else if ext.is_empty() || p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
    out
}
