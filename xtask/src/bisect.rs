//! `cargo xtask bisect FILE --good REV [--bad REV] FINDING`: the first commit on the first-parent
//! line from GOOD to BAD (default HEAD) whose `cpl-harness` makes FILE show FINDING
//! (`cpl_cases::shows`: `--has TEXT`, `--origin AT` or `--differ ON`, with `--exit N` and `--on ON`), as one
//! `cpl-bisect/1` record (signals.md 6). With `--opt` instead of revisions, the optimizer
//! transform of this checkout's build that first shows it (`cpl-cases opt`, over `--opt-limit`). Each tried commit builds in its own worktree into the
//! shared `target/rev-build`, as `perf --diff` does, and one that doesn't build is skipped. Run it
//! in the background: each build takes up to a minute.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Where the first commit that shows a finding is, among commits `0..n` of which the last shows
/// it and the one before the first doesn't.
#[derive(Debug, PartialEq)]
pub enum Found {
    First(usize),
    /// Somewhere in `from..=to`: the commits between were skipped.
    Between(usize, usize),
}

/// Bisects `0..n` with `shows` (`None`: the commit doesn't build), trying the untried commit
/// nearest the middle of what is still open; and the commits skipped.
pub fn first_bad(
    n: usize,
    shows: &mut dyn FnMut(usize) -> Option<bool>,
) -> (Found, BTreeSet<usize>) {
    let (mut from, mut to) = (0, n - 1);
    let mut skipped = BTreeSet::new();
    loop {
        let open: Vec<usize> = (from..to).filter(|i| !skipped.contains(i)).collect();
        let Some(&mid) = open.get(open.len() / 2) else {
            let found = if from == to {
                Found::First(to)
            } else {
                Found::Between(from, to)
            };
            return (found, skipped);
        };
        match shows(mid) {
            Some(true) => to = mid,
            Some(false) => from = mid + 1,
            None => {
                skipped.insert(mid);
            }
        }
    }
}

fn q(s: &str) -> String {
    format!("{s:?}")
}

pub fn main(root: &Path, args: &[String]) -> u8 {
    if args.iter().any(|a| a == "--opt") {
        let rest: Vec<String> = args.iter().filter(|a| *a != "--opt").cloned().collect();
        return crate::fuzz::main(root, "opt", &rest);
    }
    let usage = |why: &str| {
        eprintln!("bisect: {why}\nusage: cargo xtask bisect FILE (--good REV [--bad REV] | --opt) (--has TEXT | --origin AT | --differ ON) [--exit N] [--on ON]");
        2
    };
    let value = |flag: &str| {
        let i = args.iter().position(|a| a == flag)?;
        args.get(i + 1).cloned()
    };
    let (Some(file), Some(good)) = (args.first(), value("--good")) else {
        return usage("needs FILE and --good REV");
    };
    let Ok(file) = std::fs::canonicalize(file) else {
        return usage("FILE is unreadable");
    };
    let bad = value("--bad").unwrap_or_else(|| "HEAD".into());
    let mut finding = Vec::new();
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--good" | "--bad" => drop(it.next()),
            _ => finding.push(a.as_str()),
        }
    }
    let sha = |rev: &str| crate::output(root, "git", &["rev-parse", "--verify", rev]);
    let (Some(good), Some(bad)) = (
        sha(&format!("{good}^{{commit}}")),
        sha(&format!("{bad}^{{commit}}")),
    ) else {
        return usage("GOOD or BAD names no commit");
    };
    let (good, bad) = (good.trim().to_string(), bad.trim().to_string());
    let range = format!("{good}..{bad}");
    let list = crate::output(
        root,
        "git",
        &["rev-list", "--first-parent", "--reverse", &range],
    );
    let commits: Vec<String> = list.unwrap_or_default().lines().map(String::from).collect();
    if commits.last() != Some(&bad) {
        return usage("BAD is not on GOOD's first-parent line, after it");
    }
    if crate::status(
        root,
        "cargo",
        &["build", "-q", "-p", "cpl-cases", "--bin", "cpl-cases"],
    ) != 0
    {
        return 1;
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), PathBuf::from);
    let cases = target.join("debug/cpl-cases");
    let mut tried = 0;
    let mut shows = |sha: &str| -> Option<bool> {
        let bin = crate::perfdiff::rev_binary(root, sha, "cpl-harness", None)?;
        tried += 1;
        let mut cmd = std::process::Command::new(&cases);
        cmd.arg("shows")
            .arg(&file)
            .args(&finding)
            .arg("--bin")
            .arg(&bin);
        let code = cmd
            .current_dir(root.join("target/rev").join(sha))
            .status()
            .ok()?
            .code();
        match code {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        }
    };
    let id = format!(
        "{{\"schema\":\"cpl-id/1\",\"good\":{},\"bad\":{},\"file\":{}}}",
        q(&good),
        q(&bad),
        q(&file.to_string_lossy())
    );
    println!("{id}");
    let ends = |why: &str| {
        println!(
            "{{\"schema\":\"cpl-end/1\",\"records\":0,\"why\":{}}}",
            q(why)
        );
        2
    };
    match (shows(&good), shows(&bad)) {
        (Some(false), Some(true)) => {}
        (None, _) => return ends("GOOD doesn't build, or `cpl-cases shows` failed on it"),
        (_, None) => return ends("BAD doesn't build, or `cpl-cases shows` failed on it"),
        (Some(true), _) => return ends("GOOD's build already shows the finding"),
        (_, Some(false)) => return ends("BAD's build doesn't show the finding"),
    }
    let (found, skipped) = first_bad(commits.len(), &mut |i| shows(&commits[i]));
    let (from, to) = match found {
        Found::First(i) => (i, i),
        Found::Between(a, b) => (a, b),
    };
    let first = (from == to).then(|| commits[to].as_str());
    let subject =
        |c: &str| crate::output(root, "git", &["log", "-1", "--format=%s", c]).unwrap_or_default();
    let skipped: Vec<String> = skipped.iter().map(|&i| q(&commits[i])).collect();
    println!(
        "{{\"schema\":\"cpl-bisect/1\",\"first\":{},\"subject\":{},\"from\":{},\"to\":{},\"tried\":{tried},\"skipped\":[{}],\"next\":{}}}",
        first.map_or("null".into(), q),
        first.map_or("null".into(), |c| q(subject(c).trim())),
        q(&commits[from]),
        q(&commits[to]),
        skipped.join(","),
        q(&format!("git show {}", commits[to])),
    );
    println!("{{\"schema\":\"cpl-end/1\",\"records\":1}}");
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bisect_names_a_planted_breaking_commit() {
        for planted in [0, 6, 19] {
            let mut tried = 0;
            let (found, skipped) = first_bad(20, &mut |i| {
                tried += 1;
                Some(i >= planted)
            });
            assert_eq!(found, Found::First(planted));
            assert!(skipped.is_empty() && tried <= 5, "{planted}: {tried} tries");
        }
    }

    #[test]
    fn a_commit_that_does_not_build_is_skipped_and_can_leave_a_range() {
        let (found, skipped) = first_bad(20, &mut |i| (i != 7).then_some(i >= 9));
        assert_eq!(found, Found::First(9));
        assert!(skipped.len() <= 1);
        let (found, skipped) = first_bad(20, &mut |i| (i != 8).then_some(i >= 9));
        assert_eq!(
            (found, skipped.into_iter().collect::<Vec<_>>()),
            (Found::Between(8, 9), vec![8])
        );
    }
}
