//! The programs the corpus suites walk, shared so none drifts: the corpus and
//! conformance sources. A frozen v0.2 port (`tests/v02-snapshot/<id>/port.cp`)
//! records what an old release accepted, so only its pinned release builds it
//! (`pinned_release.rs`); today's checker sees the live ports instead.

use std::path::{Path, PathBuf};

/// The problem directory a port's tests live in: its own for a corpus port,
/// `corpus/problems/<id>` for a snapshot port.
pub fn problem_dir(port: &Path) -> PathBuf {
    let dir = port.parent().unwrap_or(port);
    match (dir.parent(), dir.file_name()) {
        (Some(snap), Some(id)) if snap.ends_with("tests/v02-snapshot") => {
            crate::package(&snap.join("../.."), &id.to_string_lossy())
        }
        _ => dir.to_path_buf(),
    }
}

/// The `.cp` files one directory down from the corpus problems and the
/// conformance cases that the old pipeline runs: what its build-and-agree suites run.
pub fn corpus_and_conformance(repo: &Path) -> Vec<PathBuf> {
    shipped(repo)
        .into_iter()
        .filter(|p| old_pipeline_runs(p))
        .collect()
}

/// Whether the old pipeline runs `path`: a case headed `// engines: next` is one only cpl-driver
/// runs (cpl-conform's routing), so the old pipeline's harnesses skip it through that header
/// rather than meet a case its frozen crates can't build (core-08's blanket-impl default
/// overflows the frozen lowerer's stack and aborts the whole test binary).
pub fn old_pipeline_runs(path: &Path) -> bool {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    !(text.lines())
        .map_while(|l| l.trim_start().strip_prefix("//"))
        .filter_map(|rest| rest.trim_start().strip_prefix("engines:"))
        .any(|v| v.trim() == "next")
}

/// The corpus and conformance sources without the snapshot: what the idiom
/// and perf gates judge. The snapshot is a frozen regression input, never
/// rewritten to meet today's taste.
pub fn shipped(repo: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let conformance = std::fs::read_dir(repo.join("spec/conformance"))
        .into_iter()
        .flatten();
    let dirs = conformance
        .flatten()
        .map(|d| d.path())
        .filter(|d| d.is_dir());
    for dir in crate::packages(repo).into_iter().chain(dirs) {
        let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
        found.extend(
            files
                .map(|f| f.path())
                .filter(|p| p.extension().is_some_and(|ext| ext == "cp")),
        );
    }
    found.sort();
    found
}

/// Problems with a live port outside `corpus/sets/v03.txt` (not yet
/// re-ported) and no frozen copy under `tests/v02-snapshot/`.
pub fn v02_ports_without_snapshot(repo: &Path) -> Vec<String> {
    let v03 = std::fs::read_to_string(repo.join("corpus/sets/v03.txt")).unwrap_or_default();
    let v03: std::collections::HashSet<&str> = v03.lines().map(str::trim).collect();
    let mut missing: Vec<String> = corpus_and_conformance(repo)
        .iter()
        .filter(|p| p.file_name().is_some_and(|n| n == "port.cp"))
        .filter_map(|p| {
            let dir = p.parent()?;
            let id = dir.file_name()?.to_str()?;
            let live = !dir.parent()?.ends_with("v02-snapshot");
            let frozen = repo.join("tests/v02-snapshot").join(id).join("port.cp");
            (live && !v03.contains(id) && !frozen.is_file()).then(|| id.to_string())
        })
        .collect();
    missing.sort();
    missing
}

#[cfg(test)]
mod old_pipeline_tests {
    use super::*;

    #[test]
    fn a_case_only_cpl_next_runs_is_off_the_old_pipeline() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let case = |rel: &str| repo.join("spec/conformance").join(rel);
        assert!(!old_pipeline_runs(&case(
            "core-08/assoc-default-bound-met-through-its-default.cp"
        )));
        assert!(old_pipeline_runs(&case(
            "core-08/blanket-impl-bound-unmet-by-its-argument.cp"
        )));
        let all = corpus_and_conformance(&repo);
        assert!(all.len() > 1000, "{} programs", all.len());
        assert!(all.iter().all(|p| old_pipeline_runs(p)));
    }
}
