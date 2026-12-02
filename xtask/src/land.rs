//! `cargo xtask land`: rebase on origin/main, check the allowlist didn't grow, push.
//! A push that loses a race rebases and tries again (handbook/design/v2/09).
use std::path::Path;

pub fn main(root: &Path, _args: &[String]) -> bool {
    let dirty = crate::output(
        root,
        "git",
        &["status", "--porcelain", "--untracked-files=no"],
    );
    if let Some(why) = refusal(dirty.as_deref()) {
        eprintln!("land: {why}");
        return false;
    }
    for attempt in 1..=3 {
        if !crate::run(root, "git", &["fetch", "-q", "origin", "main"]) {
            eprintln!("land: fetch failed");
            return false;
        }
        if !crate::run(root, "git", &["rebase", "-q", "origin/main"]) {
            let _ = crate::run(root, "git", &["rebase", "--abort"]);
            eprintln!("land: the rebase on origin/main conflicts; resolve it and land again");
            return false;
        }
        if !crate::arch::check(root, Some("origin/main"), false, false) {
            eprintln!("land: arch failed; nothing pushed");
            return false;
        }
        if crate::run(root, "git", &["push", "-q", "origin", "HEAD:main"]) {
            eprintln!("land: pushed");
            return true;
        }
        eprintln!("land: push rejected (attempt {attempt}); rebasing again");
    }
    false
}

/// Why land can't start, from `git status --porcelain`: a rebase refuses a dirty tree, and
/// saying "conflicts" then sends the reader after a conflict that isn't there.
fn refusal(status: Option<&str>) -> Option<String> {
    let Some(status) = status else {
        return Some("git status failed".into());
    };
    let files: Vec<&str> = (status.lines()).filter_map(|l| l.get(3..)).collect();
    (!files.is_empty()).then(|| {
        format!(
            "uncommitted changes in {}; commit or stash them, then land",
            files.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_dirty_tree_is_named_not_called_a_conflict() {
        let why = super::refusal(Some(" M tests/status.tsv\nM  a.rs\n")).unwrap();
        assert_eq!(
            why,
            "uncommitted changes in tests/status.tsv, a.rs; commit or stash them, then land"
        );
        assert_eq!(super::refusal(Some("")), None);
        assert!(super::refusal(None).is_some());
    }
}
