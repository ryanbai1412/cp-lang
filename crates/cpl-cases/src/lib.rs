//! The cases: what a case file says it should do (`header`), every case's recorded verdict
//! (`status`), and where the cases are (`discover`). One format, one status file, one runner
//! (plan/next/design/testing.md).

pub mod artifact;
pub mod codecov;
pub mod counts;
pub mod determinism;
pub mod diags;
pub mod fuzz;
pub mod header;
pub mod health;
pub mod ident;
// By path, not a dependency: a compiler edit changes `cpl-build-id`, which would rebuild the
// runner.
#[path = "../../cpl-build-id/src/tree.rs"]
pub mod tree;

/// The crate whose binaries (`cpl-dev`, `cpl-harness`) case runs drive and identify.
pub const HARNESS: &str = "cpl-cases-bin";
pub mod reduce;
pub mod run;
pub mod shard;
pub mod shows;
pub mod status;
pub mod std_rename;
pub mod triage;
pub mod why;

use std::path::{Path, PathBuf};

pub use header::{header_input, header_values, marked_lines, parse_header, unquote, Expect, HERE};

/// What a case run may write to the tracked status and instance ledgers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ledger {
    Check,
    #[default]
    Record,
    Bless,
}

impl Ledger {
    pub fn recording(bless: bool) -> Self {
        if bless {
            Self::Bless
        } else {
            Self::Record
        }
    }
}

/// A conformance case: its id (the path under `spec/conformance/`) and its file.
#[derive(Clone, Debug)]
pub struct Case {
    pub id: String,
    pub path: PathBuf,
}

/// Every case under `<root>/spec/conformance` whose id contains `filter`, sorted by path.
pub fn discover(root: &Path, filter: Option<&str>) -> Vec<Case> {
    let dir = root.join("spec").join("conformance");
    let mut paths = Vec::new();
    walk(&dir, &mut paths);
    paths.sort();
    (paths.into_iter())
        .filter_map(|path| {
            let id = path
                .strip_prefix(&dir)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            filter
                .is_none_or(|f| id.contains(f))
                .then_some(Case { id, path })
        })
        .collect()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "cp") {
            out.push(path);
        }
    }
}
