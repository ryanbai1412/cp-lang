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
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root.join("crates"))
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default();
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
    let mut out = Vec::new();
    let mut stack = vec![dir.join("src")];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}
