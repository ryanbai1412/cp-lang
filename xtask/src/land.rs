//! `cargo xtask land`: rebase the committed tip on origin/main, verify the rebased
//! candidate in the hook's isolated worktree, push, and follow it here.
//! --list prints the broader suites a change reaches for optional local replay.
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
    // Hold the same lock as the hook. A rebase needs fresh tests, but the
    // unchanged crates can use the exact paths where the hook built them.
    let Ok(lock) = crate::artifact::open(root.join("target/commit.lock")) else {
        eprintln!("land: can't open target/commit.lock");
        return false;
    };
    if lock.lock().is_err() {
        eprintln!("land: can't lock target/commit.lock");
        return false;
    }
    let Some(start) = crate::output(root, "git", &["rev-parse", "HEAD"]) else {
        eprintln!("land: git rev-parse failed");
        return false;
    };
    let start = start.trim();
    let Some(tree) = checkout(root, "target/commit", start) else {
        eprintln!("land: can't check {start} out in target/commit");
        return false;
    };
    // During rollout older checkouts still pass this spelling. It skips nothing.
    if !args.is_empty() && args != ["--no-suites"] {
        eprintln!("usage: cargo xtask land [--list]");
        return false;
    }
    match push(root, &tree) {
        Some(pushed) => follow(root, start, &pushed),
        None => false,
    }
}

/// Both detached worktrees are protected by the hook's lock.
fn checkout(root: &Path, path: &str, sha: &str) -> Option<std::path::PathBuf> {
    let wt = root.join(path);
    if !wt.join(".git").exists() {
        let _ = crate::output(root, "git", &["worktree", "prune"]);
        let path = wt.to_string_lossy();
        crate::output(
            root,
            "git",
            &["worktree", "add", "-q", "--detach", &path, sha],
        )?;
    }
    let _ = crate::output(&wt, "git", &["rebase", "--abort"]);
    crate::output(&wt, "git", &["checkout", "-q", "--force", "--detach", sha])?;
    Some(wt)
}

// A concurrent fetch in the editing checkout can advance the shared tracking
// ref while Git is locking it. Require a successful fetch even after that race.
fn fetch_main(tree: &Path, mut fetch: impl FnMut() -> bool) -> bool {
    let tracking = || crate::output(tree, "git", &["rev-parse", "--verify", "origin/main"]);
    let before = tracking();
    if fetch() {
        return true;
    }
    if before == tracking() {
        return false;
    }
    eprintln!("land: origin/main moved during fetch; retrying once");
    fetch()
}

/// Rebase checks out main before replaying our edits. Doing that in the build
/// tree touches even byte-identical compiler sources, invalidating Cargo's
/// incremental build. Only check out the final result there.
fn rebase(root: &Path, tree: &Path) -> Option<()> {
    if crate::output(
        tree,
        "git",
        &["merge-base", "--is-ancestor", "origin/main", "HEAD"],
    )
    .is_some()
    {
        return Some(());
    }
    let head = crate::output(tree, "git", &["rev-parse", "HEAD"])?;
    let scratch = checkout(root, "target/land-rebase", head.trim())?;
    if !crate::run(&scratch, "git", &["rebase", "-q", "origin/main"]) && !regenerate(&scratch) {
        let _ = crate::run(&scratch, "git", &["rebase", "--abort"]);
        return None;
    }
    let candidate = crate::output(&scratch, "git", &["rev-parse", "HEAD"])?;
    crate::output(
        tree,
        "git",
        &["checkout", "-q", "--detach", candidate.trim()],
    )?;
    Some(())
}

fn push(root: &Path, tree: &Path) -> Option<String> {
    for attempt in 1..=3 {
        if !fetch_main(tree, || {
            crate::run(tree, "git", &["fetch", "-q", "origin", "main"])
        }) {
            eprintln!("land: fetch failed");
            return None;
        }
        if rebase(root, tree).is_none() {
            eprintln!("land: could not rebase the candidate on origin/main");
            return None;
        }
        // Use the candidate's tooling and its own build directory on every attempt.
        if !fresh_generated(tree)
            || !std::process::Command::new("cargo")
                .current_dir(tree)
                .env_remove("CARGO_TARGET_DIR")
                .args(["xtask", "check", "--candidate", "--land"])
                .status()
                .is_ok_and(|s| s.success())
        {
            eprintln!("land: candidate failed; nothing pushed");
            return None;
        }
        if crate::run(tree, "git", &["push", "-q", "origin", "HEAD:main"]) {
            eprintln!("land: pushed");
            return crate::output(tree, "git", &["rev-parse", "HEAD"]).map(|s| s.trim().into());
        }
        eprintln!("land: push rejected (attempt {attempt}); rebasing again");
    }
    None
}

/// Move this checkout from `start` onto `pushed`: commits made here while land ran are
/// replayed on it and uncommitted edits are kept. Land succeeded either way; a checkout that
/// can't follow is left as it was, with the command that would.
fn follow(root: &Path, start: &str, pushed: &str) -> bool {
    let onto = ["rebase", "-q", "--autostash", "--onto", pushed, start];
    if !crate::run(root, "git", &onto) {
        let _ = crate::run(root, "git", &["rebase", "--abort"]);
        eprintln!(
            "land: this checkout stays on {start}; to follow: git {}",
            onto.join(" ")
        );
    }
    true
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

pub fn subjects_ok(root: &Path) -> bool {
    let Some(log) = crate::output(
        root,
        "git",
        &[
            "log",
            "--no-merges",
            "-z",
            "--format=%B",
            "origin/main..HEAD",
        ],
    ) else {
        return false;
    };
    log.split_terminator('\0')
        .all(|msg| crate::evidence::message_ok(root, msg))
}

pub fn subject_ok(root: &Path, subject: &str) -> bool {
    let agents = std::fs::read_to_string(root.join("AGENTS.md")).unwrap_or_default();
    let bad = bad_subjects(&areas(&agents), &format!("commit {subject}"));
    for b in &bad {
        eprintln!("{b}");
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
        let area = head.split_once('(').map_or(head, |(a, scope)| {
            match scope.ends_with(')')
                && scope.len() > 1
                && !scope[..scope.len() - 1].contains(['(', ')'])
            {
                true => a,
                false => "",
            }
        });
        if !areas.iter().any(|a| a == area) {
            return Some(format!("`{area}` is not an area AGENTS.md lists"));
        }
        if summary.starts_with(char::is_uppercase)
            || summary.trim().is_empty()
            || summary.starts_with(char::is_whitespace)
        {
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

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;
    use std::process::Command;

    pub(crate) fn git(dir: &Path, args: &[&str]) -> bool {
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
    fn a_rebase_keeps_unchanged_build_inputs_fresh() {
        let dir = stopped_rebase("incremental", false);
        assert!(git(&dir, &["rebase", "--abort"]));
        let wt = super::checkout(&dir, "target/commit", "HEAD").unwrap();
        let input = wt.join("in/c");
        // Make even a quick rewrite observable on a coarse filesystem clock.
        std::fs::File::open(&input)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))
            .unwrap();
        let modified = || input.metadata().unwrap().modified().unwrap();
        let before = modified();
        super::rebase(&dir, &wt).unwrap();
        assert_eq!(modified(), before);
        assert_eq!(
            std::fs::read_to_string(wt.join("out.txt")).unwrap(),
            "a\nb\nc\n"
        );
        assert!(git(
            &wt,
            &["merge-base", "--is-ancestor", "origin/main", "HEAD"]
        ));
        assert!(git(&wt, &["diff", "--quiet", "HEAD"]));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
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
        assert!(hook.contains("cargo xtask check --candidate"));
        assert!(hook.contains("scripts/status.py --staged"));
        assert!(hook.contains("git read-tree --reset -u"));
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
    fn a_racing_fetch_must_still_finish_successfully() {
        let dir = stopped_rebase("fetch", false);
        assert!(git(&dir, &["rebase", "--abort"]));
        let mut calls = 0;
        assert!(super::fetch_main(&dir, || {
            calls += 1;
            if calls == 1 {
                assert!(git(
                    &dir,
                    &["update-ref", "refs/remotes/origin/main", "HEAD"]
                ));
                return false;
            }
            git(&dir, &["fetch", "-q", "origin", "main"])
        }));
        assert_eq!(calls, 2);
        assert!(!super::fetch_main(&dir, || {
            calls += 1;
            false
        }));
        assert_eq!(calls, 3);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// Land tests the committed tip in `target/commit`, where an edit here isn't; after the push
    /// this checkout follows onto the pushed commit, keeping a commit made meanwhile and the
    /// uncommitted edit.
    #[test]
    fn land_tests_the_tip_apart_and_the_checkout_follows() {
        let tmp = std::env::temp_dir().join(format!("xtask-land-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let dir = tmp.join("work");
        std::fs::create_dir_all(&dir).unwrap();
        let put = |d: &Path, p: &str, s: &str| crate::artifact::write(d.join(p), s).unwrap();
        let read = |d: &Path, p: &str| std::fs::read_to_string(d.join(p)).unwrap();
        let head = |d: &Path| crate::output(d, "git", &["rev-parse", "HEAD"]).unwrap();
        assert!(git(&dir, &["init", "-q"]));
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@t"),
            ("commit.gpgsign", "false"),
        ] {
            assert!(git(&dir, &["config", k, v]));
        }
        put(&dir, ".gitignore", "/target/\n");
        put(&dir, "a.txt", "a\n");
        put(&dir, "b.txt", "b\n");
        assert!(git(&dir, &["add", "-A"]) && git(&dir, &["commit", "-q", "-m", "base"]));
        let start = head(&dir);
        put(&dir, "a.txt", "edited\n");
        let wt = super::checkout(&dir, "target/commit", start.trim()).unwrap();
        assert_eq!(
            read(&wt, "a.txt"),
            "a\n",
            "the tree has the tip, not the edit"
        );
        put(&wt, "b.txt", "pushed\n");
        assert!(git(&wt, &["commit", "-q", "-am", "pushed"]));
        let pushed = head(&wt);
        put(&dir, "c.txt", "c\n");
        assert!(git(&dir, &["add", "c.txt"]) && git(&dir, &["commit", "-q", "-m", "later"]));
        assert!(super::follow(&dir, start.trim(), pushed.trim()));
        assert_eq!(read(&dir, "b.txt"), "pushed\n");
        assert_eq!(read(&dir, "c.txt"), "c\n");
        assert_eq!(read(&dir, "a.txt"), "edited\n");
        let parent = crate::output(&dir, "git", &["rev-parse", "HEAD~1"]).unwrap();
        assert_eq!(parent, pushed);
        put(&wt, "b.txt", "left over\n");
        let again = super::checkout(&dir, "target/commit", pushed.trim()).unwrap();
        assert_eq!(
            read(&again, "b.txt"),
            "pushed\n",
            "a reused tree drops what it was left with"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
