//! A run's identity (signals.md 3.2 rule 3): the `cpl-id/1` line a case run writes beside its
//! rows (`id.txt`) and prints under its counts, and whether a report read later still describes
//! the checkout's sources. A report from another build is labelled, never passed off as current.
use crate::triage::quote;
use std::path::Path;

/// The `cpl-id/1` line of a run over `root`'s checkout: its build id, `git describe` with
/// `-dirty` for uncommitted edits, the checkout and whether C++ ran.
pub fn line(root: &Path, cxx: bool) -> String {
    let tree = std::process::Command::new("git")
        .args(["describe", "--always", "--dirty"])
        .current_dir(root)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "no git".into());
    let at = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let config = if cxx { "cxx" } else { "front" };
    format!(
        "{{\"schema\":\"cpl-id/1\",\"build\":{},\"tree\":{},\"root\":{},\"config\":{}}}",
        quote(&crate::build_id::of(root, crate::HARNESS)),
        quote(&tree),
        quote(&at.display().to_string()),
        quote(config)
    )
}

/// The build id an identity line names; none for a line in another format.
pub fn build_of(line: &str) -> Option<String> {
    let v = cpl_json::parse(line.trim()).ok()?;
    let build = v.get("build")?.as_str()?;
    Some(build.to_string())
}

/// A `cpl-stale/1` record when `line` names another build than `now` (the checkout's), saying
/// what reruns it; none when it is current.
pub fn stale(line: &str, now: &str, rerun: &str) -> Option<String> {
    let was = build_of(line);
    if was.as_deref() == Some(now) {
        return None;
    }
    Some(format!(
        "{{\"schema\":\"cpl-stale/1\",\"was\":{},\"now\":{},\"next\":{}}}",
        was.map_or("null".into(), |b| quote(&b)),
        quote(now),
        quote(rerun)
    ))
}

/// The identity line a run left in `dir`, or a `cpl-id/1` line naming no build.
pub fn read(dir: &Path) -> String {
    let text = std::fs::read_to_string(dir.join("id.txt")).unwrap_or_default();
    match build_of(&text) {
        Some(_) => text.trim().to_string(),
        None => "{\"schema\":\"cpl-id/1\",\"build\":null}".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runs_line_names_the_checkouts_build() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let l = line(&root, false);
        let now = crate::build_id::of(&root, crate::HARNESS);
        assert_eq!(build_of(&l).as_deref(), Some(now.as_str()), "{l}");
        assert!(l.contains("\"config\":\"front\""), "{l}");
        assert_eq!(stale(&l, &now, "rerun"), None);
    }

    #[test]
    fn a_report_from_another_build_or_none_is_stale() {
        let old = "{\"schema\":\"cpl-id/1\",\"build\":\"aaaa\"}";
        let s = stale(old, "bbbb", "cargo xtask cases").unwrap();
        assert!(
            s.contains("\"was\":\"aaaa\"") && s.contains("\"now\":\"bbbb\""),
            "{s}"
        );
        let text = "build aaaa at v1-dirty, front end and engines";
        assert!(stale(text, "bbbb", "x").unwrap().contains("\"was\":null"));
    }
}
