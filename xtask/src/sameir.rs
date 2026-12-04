//! `cargo xtask same-ir REV [--only SUBSTR] [--self-test]`: whether the checkout builds every
//! case to the same program REV does (link.md 7.1, check `refactor.same-ir`). It builds
//! `cpl-dev` at REV in a worktree under `target/same-ir/`, sharing `CARGO_TARGET_DIR=target/same-ir`
//! so only changed crates rebuild, and keeps it at `target/frozen/<sha>/cpl-dev` (a cold build
//! is far over 3 minutes); the checkout's build is frozen beside it. Each case of `CASES` is
//! built by `cpl-dev emitted --batch`, a shard of cases per process loading std once, with
//! events off and on: the diagnostics, `Program::emitted()` and what link reached, with the
//! compiler line each message records masked. The head runs twice,
//! and a case whose two head runs differ is `nondeterministic` apart from a base/head
//! difference. The generic stage (lower.md 7.1) compares every lowering answer, `{:#?}` by
//! query and key, over the cases and std's own bodies, and with `--mutants` every recovery
//! mutant and prefix too (link.md 7.1 says which commits run them). Each run gives one digest
//! per file; a file whose digests differ is run alone to name its first differing line. It
//! fails on any difference; link's time is a report only.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

/// Every program a case runner builds: the conformance cases, the driver's programs and the
/// corpus.
const CASES: [&str; 3] = [
    "spec/conformance",
    "crates/cpl-driver/tests/programs",
    "corpus/problems",
];

/// The `cpl-dev` arguments of each comparison of the link stage, before the file.
const MODES: &[&[&str]] = &[&["emitted"], &["emitted", "--events"]];

/// The `cpl-dev` arguments of the generic stage (lower.md 7.1): every lowering answer, run over
/// the cases and the recovery mutants too, and once with no file for std's own bodies.
const GENERIC: &[&str] = &["emitted", "--lowered"];
const STD: &[&str] = &["emitted", "--std-bodies"];

/// The parent of 4f109eddf ("keep while true a loop only return leaves"), whose lowering of
/// a loop the loop cases under `SELF_TEST.1` show, so `--self-test` must find a difference.
/// It compares lowered IR, since that commit's `cpl-dev` has no `emitted`.
const SELF_TEST: (&str, &str) = ("4f109eddf128958b7cbcc76eb0bf96c6f2d49abc^", "core-01/");
const SELF_TEST_MODES: &[&[&str]] = &[&["dump-ir", "--stage", "raw"]];

/// A file whose batch digests differ but whose two single runs agree: a run-to-run difference.
const RERUN_AGREES: &str = "the batch digests differ, a single run of each agrees";

const USAGE: &str =
    "usage: cargo xtask same-ir REV [--stage link|generic] [--mutants] [--only SUBSTR] | --self-test";

pub fn main(root: &Path, args: &[String]) -> bool {
    let only = (args.iter().position(|a| a == "--only")).and_then(|i| args.get(i + 1));
    let self_test = args.iter().any(|a| a == "--self-test");
    let with_mutants = args.iter().any(|a| a == "--mutants") && only.is_none();
    let stage = (args.iter().position(|a| a == "--stage")).and_then(|i| args.get(i + 1));
    let (link, generic) = match stage.map(String::as_str) {
        None => (true, !self_test),
        Some("link") => (true, false),
        Some("generic") => (false, true),
        Some(_) => {
            eprintln!("{USAGE}");
            return false;
        }
    };
    let rev = match (self_test, args.first().filter(|a| !a.starts_with("--"))) {
        (true, _) => SELF_TEST.0.to_string(),
        (false, Some(rev)) => rev.clone(),
        (false, None) => {
            eprintln!("{USAGE}");
            return false;
        }
    };
    let only = if self_test {
        Some(SELF_TEST.1)
    } else {
        only.map(String::as_str)
    };
    let commit = format!("{rev}^{{commit}}");
    let Some(sha) = crate::output(root, "git", &["rev-parse", "--verify", "-q", &commit]) else {
        eprintln!("same-ir: no commit `{rev}`");
        return false;
    };
    let sha = sha.trim();
    let (Some(base), Some(head)) = (base_binary(root, sha), head_binary(root)) else {
        return false;
    };
    let cases: Vec<PathBuf> = (CASES.iter())
        .flat_map(|d| programs(&root.join(d)))
        .filter(|p| only.is_none_or(|o| p.to_string_lossy().contains(o)))
        .collect();
    let modes = if self_test { SELF_TEST_MODES } else { MODES };
    let mut jobs: Vec<(PathBuf, &[&str])> = Vec::new();
    if link {
        jobs.extend((cases.iter()).flat_map(|c| modes.iter().map(move |m| (c.clone(), *m))));
    }
    if generic {
        let mutants = match with_mutants {
            true => match mutants(root) {
                Some(m) => m,
                None => return false,
            },
            false => Vec::new(),
        };
        jobs.extend((cases.iter().cloned().chain(mutants)).map(|c| (c, GENERIC)));
        jobs.extend(only.is_none().then(|| (PathBuf::new(), STD)));
    }
    let (found, base_us, head_us) = match self_test {
        true => (compare(&jobs, (&base, root), (&head, root)), 0, 0),
        false => batched(root, &jobs, (&base, root), (&head, root)),
    };
    let _ = std::fs::remove_dir_all(head.parent().unwrap_or(&head));
    for f in &found {
        println!("{f}");
    }
    let short = &sha[..sha.len().min(10)];
    let differ = found.iter().filter(|f| f.starts_with("differs")).count();
    let unstable = found.len() - differ;
    println!(
        "same-ir {short}: {differ} differences over {} runs of {} cases{}",
        jobs.len(),
        cases.len(),
        match unstable {
            0 => String::new(),
            n => format!(", {n} nondeterministic"),
        }
    );
    if !self_test && link {
        let ratio = head_us as f64 / base_us.max(1) as f64;
        println!(
            "same-ir link stage time (a report, not a gate): base {} ms, head {} ms, ratio {ratio:.3}",
            base_us / 1000,
            head_us / 1000,
        );
    }
    match self_test {
        true if differ == 0 => {
            eprintln!("same-ir --self-test: {SELF_TEST:?} changed the IR, but no difference");
            false
        }
        true => true,
        false => found.is_empty(),
    }
}

/// Each `.cp` file under `dir`, in path order.
fn programs(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in crate::ws::listed(dir) {
        if p.is_dir() {
            out.extend(programs(&p));
        } else if p.extension().is_some_and(|e| e == "cp") {
            out.push(p);
        }
    }
    out
}

/// Each job, a case and the `cpl-dev` arguments to run it under, run by `base` once and `head`
/// twice, in parallel, each in the checkout it was built from: one line per job that differs,
/// in case order.
fn compare(jobs: &[(PathBuf, &[&str])], base: (&Path, &Path), head: (&Path, &Path)) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                while let Some((case, mode)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let b = emitted(base, mode, case);
                    let h = emitted(head, mode, case);
                    let again = emitted(head, mode, case);
                    let at = format!("{}\t{}", case.display(), mode.join(" "));
                    let said = match (first_difference(&b, &h), first_difference(&h, &again)) {
                        (Some(d), _) => Some(format!("differs\t{at}\t{d}")),
                        (None, Some(d)) => Some(format!("nondeterministic\t{at}\t{d}")),
                        (None, None) => None,
                    };
                    found.lock().unwrap().extend(said);
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    in_case_order(&mut found);
    found
}

/// Findings sorted by case, then by what they say.
fn in_case_order(found: &mut [String]) {
    found.sort_by(|a, b| {
        a.split('\t')
            .nth(1)
            .cmp(&b.split('\t').nth(1))
            .then(a.cmp(b))
    });
}

/// `compare` with the files of each mode in shards, each shard one `cpl-dev emitted --batch`
/// process that loads std once (the head's twice); a job with no file runs alone. Link's time
/// is what `--time` measures inside the base's and the head's first run of `MODES[0]`.
fn batched(
    root: &Path,
    jobs: &[(PathBuf, &[&str])],
    base: (&Path, &Path),
    head: (&Path, &Path),
) -> (Vec<String>, u64, u64) {
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let lists = root.join("target/same-ir/lists");
    let _ = std::fs::remove_dir_all(&lists);
    let _ = std::fs::create_dir_all(&lists);
    let mut modes: Vec<&[&str]> = Vec::new();
    for (_, m) in jobs {
        if !modes.contains(m) {
            modes.push(m);
        }
    }
    let mut shards: Vec<(&[&str], Vec<&PathBuf>)> = Vec::new();
    let mut alone: Vec<(PathBuf, &[&str])> = Vec::new();
    for mode in modes {
        let files: Vec<&PathBuf> = (jobs.iter())
            .filter(|(c, m)| *m == mode && !c.as_os_str().is_empty())
            .map(|(c, _)| c)
            .collect();
        alone.extend(
            (jobs.iter())
                .filter(|(c, m)| *m == mode && c.as_os_str().is_empty())
                .cloned(),
        );
        let size = files.len().div_ceil(workers * 4).max(1);
        shards.extend(files.chunks(size).map(|c| (mode, c.to_vec())));
    }
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    let (base_us, head_us) = (AtomicU64::new(0), AtomicU64::new(0));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((mode, files)) = shards.get(i) else {
                    break;
                };
                let list = lists.join(format!("{i}.txt"));
                let text: String = files.iter().map(|f| format!("{}\n", f.display())).collect();
                if crate::artifact::write(&list, text).is_err() {
                    found
                        .lock()
                        .unwrap()
                        .push(format!("differs\t{}\tunwritable", list.display()));
                    continue;
                }
                let time = *mode == MODES[0];
                let out = |run: &str| lists.join(format!("{i}.{run}"));
                let mut b = Records::of(batch(base, mode, &list, time, &out("base")));
                let mut h = Records::of(batch(head, mode, &list, time, &out("head")));
                let mut again = Records::of(batch(head, mode, &list, false, &out("again")));
                for f in files {
                    let key = f.display().to_string();
                    let at = format!("{key}\t{}", mode.join(" "));
                    let said = match (b.digest(&key), h.digest(&key), again.digest(&key)) {
                        (Some(b), Some(h), Some(again)) if b == h && h == again => None,
                        (Some(b), Some(h), Some(_)) if b == h => Some(format!(
                            "nondeterministic\t{at}\tthe head's two digests differ"
                        )),
                        (Some(_), Some(_), Some(_)) => {
                            let (b, h) = (emitted(base, mode, f), emitted(head, mode, f));
                            Some(match first_difference(&b, &h) {
                                Some(d) => format!("differs\t{at}\t{d}"),
                                None => format!("nondeterministic\t{at}\t{RERUN_AGREES}"),
                            })
                        }
                        _ => Some(format!("differs\t{at}\tno record: a cpl-dev run died")),
                    };
                    found.lock().unwrap().extend(said);
                }
                base_us.fetch_add(b.link_us, Ordering::Relaxed);
                head_us.fetch_add(h.link_us, Ordering::Relaxed);
                for run in ["base", "head", "again"] {
                    let _ = std::fs::remove_file(out(run));
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    found.extend(compare(&alone, base, head));
    in_case_order(&mut found);
    (found, base_us.into_inner(), head_us.into_inner())
}

/// `cpl-dev MODE --batch LIST [--time] --digest` run into `out`: one `cpl-batch/1 PATH
/// [link_us=N] digest=HEX` line per listed file, in list order.
fn batch(
    (bin, dir): (&Path, &Path),
    mode: &[&str],
    list: &Path,
    time: bool,
    out: &Path,
) -> PathBuf {
    let ran = crate::artifact::open(out).map(|f| {
        Command::new(bin)
            .args(mode)
            .arg("--batch")
            .arg(list)
            .args(time.then_some("--time"))
            .arg("--digest")
            .current_dir(dir)
            .stdin(std::process::Stdio::null())
            .stdout(f)
            .status()
    });
    if !matches!(ran, Ok(Ok(s)) if s.success()) {
        eprintln!(
            "same-ir: {} --batch {} failed",
            bin.display(),
            list.display()
        );
    }
    out.to_path_buf()
}

/// A batch run's lines read one file at a time; with `--time`, link's own time over the files
/// read so far.
struct Records {
    lines: Box<dyn Iterator<Item = std::io::Result<String>>>,
    link_us: u64,
}

impl Records {
    fn of(path: PathBuf) -> Records {
        let lines: Box<dyn Iterator<Item = std::io::Result<String>>> =
            match std::fs::File::open(path) {
                Ok(f) => Box::new(std::io::BufRead::lines(std::io::BufReader::new(f))),
                Err(_) => Box::new(std::iter::empty()),
            };
        Records { lines, link_us: 0 }
    }

    /// The digest of the next file's text, if the next line is `path`'s.
    fn digest(&mut self, path: &str) -> Option<String> {
        let line = self.lines.next()?.ok()?;
        let mut parts = line.strip_prefix("cpl-batch/1 ")?.split(' ');
        if parts.next() != Some(path) {
            return None;
        }
        let mut digest = None;
        for p in parts {
            if let Some(us) = p.strip_prefix("link_us=") {
                self.link_us += us.parse::<u64>().unwrap_or(0);
            }
            digest = digest.or(p.strip_prefix("digest=").map(str::to_string));
        }
        digest
    }
}

/// What `cpl-dev MODE FILE` printed and how it exited, run in `dir`, compiler lines masked; an
/// empty `case` names no file.
fn emitted((bin, dir): (&Path, &Path), mode: &[&str], case: &Path) -> String {
    let file = Some(case).filter(|c| !c.as_os_str().is_empty());
    let out = Command::new(bin)
        .args(mode)
        .args(file)
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .output();
    match out {
        Ok(o) => format!(
            "{}exit {:?}\n",
            masked(&String::from_utf8_lossy(&o.stdout)),
            o.status.code()
        ),
        Err(e) => format!("{}: {e}\n", bin.display()),
    }
}

/// Every damaged file the recovery mutants test makes of every corpus solution
/// (`CPL_RECOVER_ALL`), written to `target/same-ir/mutants` (`CPL_RECOVER_WRITE`) afresh.
fn mutants(root: &Path) -> Option<Vec<PathBuf>> {
    let dir = root.join("target/same-ir/mutants");
    let _ = std::fs::remove_dir_all(&dir);
    let ok = Command::new("cargo")
        .args([
            "test",
            "-q",
            "-p",
            "cpl-cases-bin",
            "--test",
            "recovery_mutants",
        ])
        .env("CPL_RECOVER_ALL", "1")
        .env("CPL_RECOVER_WRITE", &dir)
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        eprintln!("same-ir: writing the recovery mutants failed");
        return None;
    }
    Some(programs(&dir))
}

/// `text` with each `Location { .. }` a message's origin prints emptied: it is the compiler
/// line that made the message, which moves with code (`Msg::origin`).
fn masked(text: &str) -> String {
    const AT: &str = "Location {";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(AT) {
        let Some(end) = rest[i..].find('}') else {
            break;
        };
        out.push_str(&rest[..i]);
        out.push_str("Location { .. }");
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    out
}

/// The first line `a` and `b` differ at, both sides shown, or `None` when they agree.
fn first_difference(a: &str, b: &str) -> Option<String> {
    if a == b {
        return None;
    }
    let cut = |l: &str| l.chars().take(200).collect::<String>();
    let (mut la, mut lb) = (a.lines(), b.lines());
    for n in 1.. {
        match (la.next(), lb.next()) {
            (Some(x), Some(y)) if x == y => continue,
            (x, y) => {
                let x = x.map_or("<end>".into(), cut);
                let y = y.map_or("<end>".into(), cut);
                return Some(format!("line {n}: base `{x}` head `{y}`"));
            }
        }
    }
    None
}

/// `cpl-dev` built at `sha`, kept at `target/frozen/<sha>/cpl-dev`: from a worktree at
/// `target/same-ir/<sha>` made once, every REV sharing `CARGO_TARGET_DIR=target/same-ir`. A
/// lock spans the build and the copy, so a concurrent run can't copy another REV's binary.
fn base_binary(root: &Path, sha: &str) -> Option<PathBuf> {
    let shared = root.join("target/same-ir");
    std::fs::create_dir_all(&shared).ok()?;
    let lock = crate::artifact::open(root.join("target/same-ir.lock")).ok()?;
    lock.lock().ok()?;
    let kept = root.join("target/frozen").join(sha).join("cpl-dev");
    if kept.exists() {
        return Some(kept);
    }
    // One checkout for every base: cargo keys a workspace crate by its relative path and judges
    // it fresh by the files its last build read, so a second checkout would reuse the first's.
    let wt = shared.join("tree");
    let path = wt.to_string_lossy();
    match wt.join("Cargo.toml").exists() {
        true => crate::output(&wt, "git", &["checkout", "-q", "--detach", "--force", sha])?,
        false => crate::output(
            root,
            "git",
            &["worktree", "add", "-q", "--detach", &path, sha],
        )?,
    };
    eprintln!(
        "same-ir: building cpl-dev at {sha} into {}",
        shared.display()
    );
    let made = cargo_build(&wt, Some(&shared))?;
    freeze(&made, &kept)
}

/// The checkout's `cpl-dev`, copied to a folder of its own under `target/frozen/` so edits
/// made while the comparison runs don't reach it; the caller removes the folder.
fn head_binary(root: &Path) -> Option<PathBuf> {
    let made = cargo_build(root, None)?;
    let dir = format!("same-ir-head-{}", std::process::id());
    freeze(&made, &root.join("target/frozen").join(dir).join("cpl-dev"))
}

/// `cpl-dev` built from the checkout at `src`, into `target` when given.
fn cargo_build(src: &Path, target: Option<&Path>) -> Option<PathBuf> {
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "-q", "-p", "cpl-cases-bin", "--bin", "cpl-dev"]);
    cmd.args(["--message-format=json"]).current_dir(src);
    if let Some(t) = target {
        cmd.env("CARGO_TARGET_DIR", t);
    }
    let out = cmd.stderr(std::process::Stdio::inherit()).output().ok()?;
    if !out.status.success() {
        eprintln!("same-ir: cpl-dev does not build at {}", src.display());
        return None;
    }
    let made = crate::full::executable(&String::from_utf8_lossy(&out.stdout), "cpl-dev");
    made.map(PathBuf::from)
}

fn freeze(made: &Path, kept: &Path) -> Option<PathBuf> {
    let part = kept.with_extension("part");
    std::fs::create_dir_all(kept.parent()?).ok()?;
    std::fs::copy(made, &part).ok()?;
    std::fs::rename(&part, kept).ok()?;
    Some(kept.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_are_masked_and_the_first_difference_named() {
        let a = "x\nMsg { origin: Origin(Location { file: \"a.rs\", line: 3, col: 9 }) }\ny\n";
        let b = "x\nMsg { origin: Origin(Location { file: \"b.rs\", line: 7, col: 1 }) }\nz\n";
        assert_eq!(
            first_difference(&masked(a), &masked(b)).unwrap(),
            "line 3: base `y` head `z`"
        );
        assert_eq!(
            first_difference("x\n", "x\ny\n").unwrap(),
            "line 2: base `<end>` head `y`"
        );
        assert_eq!(first_difference(a, a), None);
    }
}
