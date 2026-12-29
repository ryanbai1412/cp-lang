//! `cargo xtask land`: rebase on origin/main, check the allowlist didn't grow, run the suites
//! the change reaches, push. `--list` prints those suites and runs nothing.
//! A push that loses a race rebases and tries again (handbook/design/v2/09). A rebase that
//! conflicts only in files a cheap gen.toml generator writes reruns it and goes on. What the
//! commit hook checks runs again here, so a clone without hooks pushes nothing it would stop.
use std::path::Path;

pub fn main(root: &Path, args: &[String]) -> bool {
    if args == ["--list"] {
        for (id, cmd) in crate::suites::reached(root, &crate::check::changed(root)) {
            println!("{id}\t{cmd}");
        }
        return true;
    }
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
        if !crate::run(root, "git", &["rebase", "-q", "origin/main"]) && !regenerate(root) {
            let _ = crate::run(root, "git", &["rebase", "--abort"]);
            eprintln!("land: the rebase on origin/main conflicts; resolve it and land again");
            return false;
        }
        if !fresh_generated(root) || !hook_checks(root) || !subjects_ok(root) {
            eprintln!("land: nothing pushed");
            return false;
        }
        if !crate::arch::check(root, Some("origin/main"), false, false) {
            eprintln!("land: arch failed; nothing pushed");
            return false;
        }
        if attempt == 1 && !suites(root) {
            eprintln!("land: a suite failed; nothing pushed");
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

/// Every suite the commits to push reach (`suites::reached`), each run once, the first
/// failure stopping the rest: what CI would run on them, run before they reach it.
fn suites(root: &Path) -> bool {
    let files = crate::check::changed(root);
    let reached = crate::suites::reached(root, &files);
    let ids: Vec<&str> = reached.iter().map(|(id, _)| id.as_str()).collect();
    eprintln!("land: suites {}", ids.join(" "));
    let ran = reached.iter().all(|(id, cmd)| {
        let start = std::time::Instant::now();
        let ok = crate::run(root, "sh", &["-c", cmd]);
        let took = start.elapsed().as_secs_f64();
        eprintln!(
            "land: {id} {} in {took:.0}s",
            if ok { "ok" } else { "FAILED" }
        );
        ok
    });
    // A suite that records rows (cases into tests/status.tsv) found what the commits lack.
    let dirty = crate::output(
        root,
        "git",
        &["status", "--porcelain", "--untracked-files=no"],
    );
    if let Some(d) = dirty.as_deref().filter(|d| !d.trim().is_empty()) {
        eprintln!("land: the suites changed tracked files; commit them, then land:\n{d}");
        return false;
    }
    ran
}

/// Carry a stopped rebase through conflicts in generated files: while every conflicted file is
/// one a pre-commit gen.toml entry writes, `gen.py --resolve` reruns and stages it, and the
/// rebase continues. False on any other conflict, leaving the rebase stopped.
fn regenerate(root: &Path) -> bool {
    loop {
        let Some(out) = crate::output(root, "git", &["diff", "--name-only", "--diff-filter=U"])
        else {
            return false;
        };
        let files: Vec<&str> = out.lines().collect();
        if files.is_empty() {
            return false;
        }
        let mut args = vec!["scripts/gen.py", "--resolve"];
        args.extend(&files);
        if !crate::run(root, "python3", &args) {
            return false;
        }
        eprintln!("land: regenerated {}", files.join(", "));
        let next = std::process::Command::new("git")
            .args(["rebase", "--continue"])
            .env("GIT_EDITOR", "true")
            .current_dir(root)
            .status();
        if next.is_ok_and(|s| s.success()) {
            return true;
        }
    }
}

/// The cheap (pre-commit tier) gen.toml generators rerun on the rebased tip: what they rewrite
/// (plan/STATUS.md when another commit changed its inputs, or a clone without the hook never
/// ran it) is amended into the tip, which is ours and not yet pushed.
fn fresh_generated(root: &Path) -> bool {
    if !crate::run(root, "python3", &["scripts/gen.py", "--commit-tier"]) {
        eprintln!("land: a pre-commit gen.toml generator failed");
        return false;
    }
    let dirty = crate::output(
        root,
        "git",
        &["status", "--porcelain", "--untracked-files=no"],
    );
    let Some(dirty) = dirty else { return false };
    if dirty.trim().is_empty() {
        return true;
    }
    let ours = crate::output(root, "git", &["rev-list", "--count", "origin/main..HEAD"]);
    if ours.as_deref().map(str::trim) == Some("0") {
        eprintln!("land: generated files are stale on origin/main itself:\n{dirty}");
        return false;
    }
    let files: Vec<&str> = (dirty.lines()).filter_map(|l| l.get(3..)).collect();
    eprintln!("land: regenerated {} into the tip commit", files.join(", "));
    crate::run(root, "git", &["add", "-u"])
        && crate::run(
            root,
            "git",
            &["commit", "-q", "--amend", "--no-edit", "--no-verify"],
        )
}

/// The commit hook's checks (.githooks/pre-commit) that don't read the index, over the commits
/// land pushes. `fresh_generated` stands for its `status.py --staged`, arch runs after.
const HOOK: &[&[&str]] = &[
    &["python3", "scripts/guard.py"],
    &[
        "python3",
        "-m",
        "unittest",
        "-q",
        "scripts/test_check_handbook.py",
        "scripts/test_justfile.py",
        "scripts/test_status.py",
    ],
    &["python3", "scripts/skill-gen.py", "--drift"],
];

fn hook_checks(root: &Path) -> bool {
    let range = [
        "diff",
        "--name-only",
        "--diff-filter=ACMR",
        "origin/main...HEAD",
    ];
    let Some(changed) = crate::output(root, "git", &range) else {
        return false;
    };
    let rs: Vec<&str> = (changed.lines()).filter(|f| f.ends_with(".rs")).collect();
    let mut ok = true;
    if !rs.is_empty() {
        let mut args = vec!["--check", "--edition", "2021"];
        args.extend(&rs);
        if !crate::run(root, "rustfmt", &args) {
            eprintln!("land: not formatted; run: cargo fmt --all, and commit");
            ok = false;
        }
    }
    for cmd in HOOK {
        if !crate::run(root, cmd[0], &cmd[1..]) {
            eprintln!(
                "land: `{}` failed, as the commit hook would have",
                cmd.join(" ")
            );
            ok = false;
        }
    }
    ok
}

/// Whether every commit to push has a subject of AGENTS.md's `area: summary` form; each one
/// that doesn't is named. A message that is only a trailer has no such subject.
fn subjects_ok(root: &Path) -> bool {
    let agents = std::fs::read_to_string(root.join("AGENTS.md")).unwrap_or_default();
    let log = ["log", "--no-merges", "--format=%h %s", "origin/main..HEAD"];
    let Some(log) = crate::output(root, "git", &log) else {
        eprintln!("land: git log failed");
        return false;
    };
    let bad = bad_subjects(&areas(&agents), &log);
    for b in &bad {
        eprintln!("land: {b}");
    }
    bad.is_empty()
}

/// The commit areas AGENTS.md lists: the backticked words of its `Areas:` item.
fn areas(agents: &str) -> Vec<String> {
    let Some(start) = agents.find("- Areas:") else {
        return Vec::new();
    };
    let list = &agents[start..];
    let list = &list[..list.find("An optional scope").unwrap_or(list.len())];
    (list.split('`').skip(1).step_by(2))
        .map(str::to_string)
        .collect()
}

/// Each `hash subject` line of `log` whose subject isn't `area: summary` or
/// `area(scope): summary` with a listed area, a summary that doesn't start uppercase, and at
/// most 72 characters, with why.
fn bad_subjects(areas: &[String], log: &str) -> Vec<String> {
    let why = |subject: &str| {
        let (head, summary) = subject.split_once(": ")?;
        let area = head
            .split_once('(')
            .map_or(head, |(a, scope)| match scope.ends_with(')') {
                true => a,
                false => "",
            });
        if !areas.iter().any(|a| a == area) {
            return Some(format!("`{area}` is not an area AGENTS.md lists"));
        }
        if summary.starts_with(char::is_uppercase) || summary.trim().is_empty() {
            return Some("the summary is not a lowercase imperative".to_string());
        }
        (subject.chars().count() > 72).then(|| "it is over 72 characters".to_string())
    };
    let form = "subject is not `area: summary` (AGENTS.md, Commits)";
    (log.lines().filter_map(|l| l.split_once(' ')))
        .filter_map(|(hash, subject)| match subject.contains(": ") {
            false => Some(format!("{hash}: {form}: `{subject}`")),
            true => why(subject).map(|w| format!("{hash}: {form}: {w}: `{subject}`")),
        })
        .collect()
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
    use std::path::Path;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) -> bool {
        let who = [
            ("GIT_AUTHOR_NAME", "t"),
            ("GIT_AUTHOR_EMAIL", "t@t"),
            ("GIT_COMMITTER_NAME", "t"),
            ("GIT_COMMITTER_EMAIL", "t@t"),
        ];
        (Command::new("git").args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ]))
        .args(args)
        .envs(who)
        .current_dir(dir)
        .output()
        .is_ok_and(|o| o.status.success())
    }

    /// A two-branch repo whose `out.txt` is generated from `in/*` and whose `notes.txt` is
    /// hand-written: origin/main and HEAD each add an input and regenerate, and with `notes`
    /// both also edit `notes.txt`. Left with HEAD rebasing onto origin/main, stopped.
    fn stopped_rebase(name: &str, notes: bool) -> std::path::PathBuf {
        let tmp = std::env::temp_dir().join(format!("xtask-land-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (origin, dir) = (tmp.join("origin.git"), tmp.join("work"));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        assert!(git(
            &tmp,
            &["init", "-q", "--bare", origin.to_str().unwrap()]
        ));
        assert!(git(&dir, &["init", "-q"]));
        // The temp repo's own identity: land's `rebase --continue` commits with it.
        assert!(
            git(&dir, &["config", "user.name", "t"]) && git(&dir, &["config", "user.email", "t@t"])
        );
        let put = |p: &str, s: &str| crate::artifact::write(dir.join(p), s).unwrap();
        put("scripts/gen.py", include_str!("../../scripts/gen.py"));
        put("tools/cat.py", "from pathlib import Path\nr = Path(__file__).parent.parent\n(r / 'out.txt').write_text(''.join(p.read_text() for p in sorted((r / 'in').iterdir())))\n");
        put("gen.toml", "[[gen]]\nname = \"cat\"\nfiles = [\"out.txt\"]\nwrite = [\"tools/cat.py\"]\ncheck = \"diff\"\ntier = \"pre-commit\"\n");
        let regen = || {
            assert!(Command::new("python3")
                .arg("tools/cat.py")
                .current_dir(&dir)
                .status()
                .unwrap()
                .success())
        };
        let commit =
            |m: &str| assert!(git(&dir, &["add", "-A"]) && git(&dir, &["commit", "-q", "-m", m]));
        put("in/a", "a\n");
        put("notes.txt", "base\n");
        regen();
        commit("base");
        assert!(git(
            &dir,
            &["remote", "add", "origin", origin.to_str().unwrap()]
        ));
        assert!(git(&dir, &["push", "-q", "origin", "HEAD:main"]));
        put("in/b", "b\n");
        if notes {
            put("notes.txt", "theirs\n");
        }
        regen();
        commit("theirs");
        assert!(git(&dir, &["push", "-q", "origin", "HEAD:main"]));
        assert!(git(&dir, &["reset", "-q", "--hard", "HEAD~1"]));
        put("in/c", "c\n");
        if notes {
            put("notes.txt", "mine\n");
        }
        regen();
        commit("mine");
        assert!(git(&dir, &["fetch", "-q", "origin", "main"]));
        assert!(
            !git(&dir, &["rebase", "-q", "origin/main"]),
            "the rebase conflicts"
        );
        dir
    }

    #[test]
    fn a_conflict_in_generated_files_only_is_regenerated() {
        let dir = stopped_rebase("gen", false);
        assert!(super::regenerate(&dir));
        assert_eq!(
            std::fs::read_to_string(dir.join("out.txt")).unwrap(),
            "a\nb\nc\n"
        );
        assert!(
            !dir.join(".git/rebase-merge").exists(),
            "the rebase finished"
        );
        let log = Command::new("git")
            .args(["log", "--format=%s"])
            .current_dir(&dir)
            .output();
        assert_eq!(
            String::from_utf8(log.unwrap().stdout).unwrap(),
            "mine\ntheirs\nbase\n"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn a_hand_written_conflict_still_stops() {
        let dir = stopped_rebase("hand", true);
        assert!(!super::regenerate(&dir));
        assert!(
            dir.join(".git/rebase-merge").exists(),
            "the rebase is left stopped"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn the_hook_runs_every_check_land_repeats() {
        let hook = include_str!("../../.githooks/pre-commit");
        for cmd in super::HOOK {
            assert!(
                hook.contains(&cmd.join(" ")),
                "the hook no longer runs {cmd:?}"
            );
        }
        assert!(hook.contains("scripts/status.py --staged") && hook.contains("rustfmt --check"));
    }

    /// A commit that changed a generator's input but not its output (no hook ran) gets the
    /// output amended in by land; the commit keeps its message and the tree ends clean.
    #[test]
    fn a_stale_generated_file_is_amended_into_the_tip() {
        let dir = stopped_rebase("stale", false);
        assert!(git(&dir, &["rebase", "--abort"]));
        assert!(git(&dir, &["reset", "-q", "--hard", "origin/main"]));
        crate::artifact::write(dir.join("in/d"), "d\n").unwrap();
        assert!(git(&dir, &["add", "-A"]) && git(&dir, &["commit", "-q", "-m", "no hook"]));
        assert!(super::fresh_generated(&dir));
        let out = |args: &[&str]| crate::output(&dir, "git", args).unwrap();
        assert_eq!(out(&["show", "HEAD:out.txt"]), "a\nb\nd\n");
        assert_eq!(out(&["log", "-1", "--format=%s"]).trim(), "no hook");
        assert_eq!(
            out(&["rev-list", "--count", "origin/main..HEAD"]).trim(),
            "1"
        );
        assert!(out(&["status", "--porcelain", "--untracked-files=no"]).is_empty());
        assert!(super::fresh_generated(&dir), "a fresh tip is left alone");
        assert_eq!(
            out(&["rev-list", "--count", "origin/main..HEAD"]).trim(),
            "1"
        );
    }

    #[test]
    fn a_subject_not_of_the_area_summary_form_is_refused() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let agents = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
        let areas = super::areas(&agents);
        assert!(["syntax", "check", "diag", "port", "revert"]
            .iter()
            .all(|a| areas.iter().any(|x| x == a)));
        let good = "a1 check: say a type named as a value is a type\n\
                    b2 port(cf2237h): rethink with interval map\n";
        assert_eq!(super::bad_subjects(&areas, good), Vec::<String>::new());
        let long = format!("e5 diag: {}", "x".repeat(70));
        let bad = [
            // f8d523a06 landed with only its trailer as the message.
            "c3 Co-Authored-By: Ryan Bai <61439840+ryanbai1412@users.noreply.github.com>",
            "d4 check: Say it twice",
            "f6 fix the parser",
            "g7 nope: do it",
            "h8 check(open: no close",
            &long,
        ];
        for line in bad {
            assert_eq!(super::bad_subjects(&areas, line).len(), 1, "{line}");
        }
    }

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
