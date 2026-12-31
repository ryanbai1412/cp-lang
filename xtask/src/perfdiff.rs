//! `cargo xtask perf FILE --diff REV [--by stage|query|key] [--run [--input F]] [--runs N] [--limit N] [--text]
//! [--release]`:
//! FILE's compile time on REV's build against this checkout's (signals.md 7a), one
//! `cpl-perf-diff/1` record per row, the most own time gained first. Revisions build in one
//! isolated worktree (`target/rev-build/tree`), so another REV rebuilds
//! incrementally. Each build runs N times (default 3) and a row keeps its least time, which
//! takes out most load noise. `--release` times both on [`OPTIMIZED`] builds.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUNS: usize = 3;

/// The cargo profile `--release` times: release's opt-level without its slow link-time
/// optimization (Cargo.toml), so a timed build doesn't take minutes.
pub const OPTIMIZED: &str = "ci";
const LIMIT: usize = 30;

/// (stage, query, key) to (self_us, total_us).
type Rows = BTreeMap<(String, String, String), (u64, u64)>;

pub fn main(root: &Path, args: &[String]) -> u8 {
    let usage = || {
        eprintln!("usage: cargo xtask perf FILE --diff REV [--by stage|query|key] [--runs N] [--limit N] [--text]");
        2
    };
    let value = |flag: &str| (args.iter().position(|a| a == flag)).map(|i| args.get(i + 1));
    let valued = |i: usize| {
        i > 0 && ["--diff", "--by", "--runs", "--limit", "--input"].contains(&args[i - 1].as_str())
    };
    let pos: Vec<&String> = (args.iter().enumerate())
        .filter(|(i, a)| !a.starts_with("--") && !valued(*i))
        .map(|(_, a)| a)
        .collect();
    let (Some(Some(rev)), &[file]) = (value("--diff"), &pos[..]) else {
        return usage();
    };
    let count = |flag: &str, default: usize| match value(flag) {
        None => Some(default),
        Some(v) => v.and_then(|v| v.parse().ok()).filter(|&n| n > 0),
    };
    let (Some(runs), Some(limit)) = (count("--runs", RUNS), count("--limit", LIMIT)) else {
        return usage();
    };
    let by = match value("--by") {
        None if args.iter().any(|a| a == "--run") => "key",
        None => "query",
        Some(Some(b)) if ["stage", "query", "key"].contains(&b.as_str()) => b.as_str(),
        Some(_) => return usage(),
    };
    let Ok(file) = std::fs::canonicalize(file) else {
        eprintln!("perf: no file {file}");
        return 2;
    };
    // `--run` times a run per fn; both builds read the same input, by its absolute path.
    let mut run: Vec<String> = Vec::new();
    if args.iter().any(|a| a == "--run") {
        run.push("--run".into());
        match value("--input").map(|v| v.map(std::fs::canonicalize)) {
            None => {}
            Some(Some(Ok(f))) => run.extend(["--input".into(), f.to_string_lossy().into_owned()]),
            Some(_) => return usage(),
        }
    }
    let commit = format!("{rev}^{{commit}}");
    let Some(sha) = crate::output(root, "git", &["rev-parse", "--verify", "-q", &commit]) else {
        eprintln!("perf: {rev} names no commit");
        return 2;
    };
    let sha = sha.trim();
    let profile = (args.iter().any(|a| a == "--release")).then_some(OPTIMIZED);
    let Some(head) = built(root, root, "cpl-dev", None, profile) else {
        eprintln!("perf: this checkout's cpl-driver doesn't build");
        return 1;
    };
    let Some(base) = rev_binary(root, sha, "cpl-dev", profile) else {
        eprintln!("perf: {rev}'s cpl-driver doesn't build (see the cargo output above)");
        return 1;
    };
    let old = timed(&base.bin, &base.tree, &file, (by, &run), runs);
    drop(base);
    let new = timed(&head, root, &file, (by, &run), runs);
    let (old, new) = match (old, new) {
        (Ok(old), Ok(new)) => (old, new),
        (Err(why), _) => {
            eprintln!("perf: {rev}'s build gave no rows: {why}");
            eprintln!(
                "  (`perf` landed in 92758b861, `--by stage` in fb5e85ba9, `--run` after them)"
            );
            return 1;
        }
        (_, Err(why)) => {
            eprintln!("perf: this checkout's build gave no rows: {why}");
            return 1;
        }
    };
    let text = args.iter().any(|a| a == "--text");
    print(&ranked(&old, &new), sha, by, limit, text);
    0
}

/// `cpl-cases-bin`'s `bin` built from `src` into `target` (the default when `None`) in cargo
/// profile `profile` (`dev` when `None`), or `None`.
fn built(
    root: &Path,
    src: &Path,
    bin: &str,
    target: Option<&Path>,
    profile: Option<&str>,
) -> Option<PathBuf> {
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "-q", "-p", "cpl-cases-bin", "--bin", bin]);
    cmd.args(profile.map(|p| ["--profile", p]).into_iter().flatten());
    cmd.current_dir(src);
    let dir = match target {
        Some(t) => {
            cmd.env("CARGO_TARGET_DIR", t);
            t.to_path_buf()
        }
        None => std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), Into::into),
    };
    cmd.status()
        .ok()?
        .success()
        .then(|| dir.join(out_dir(profile)).join(bin))
}

/// The folder under a target dir that cargo writes `profile`'s binaries to.
fn out_dir(profile: Option<&str>) -> &str {
    match profile {
        None | Some("dev" | "test") => "debug",
        Some("bench") => "release",
        Some(p) => p,
    }
}

/// Keep the checkout and its executable together until the caller finishes running it.
pub struct Revision {
    pub tree: PathBuf,
    pub bin: PathBuf,
    _lock: std::fs::File,
}

/// Cargo can reuse a previous checkout's absolute include paths when different
/// worktrees share a target. Keep the source path stable across revision changes.
pub fn rev_binary(root: &Path, sha: &str, bin: &str, profile: Option<&str>) -> Option<Revision> {
    let dir = root.join("target/rev-build");
    std::fs::create_dir_all(&dir).ok()?;
    let lock = crate::artifact::open(root.join("target/rev-build.lock")).ok()?;
    lock.lock().ok()?;
    let tree = dir.join("tree");
    if tree.join(".git").is_file() {
        crate::output(&tree, "git", &["checkout", "-q", "--detach", sha])?;
    } else {
        let path = tree.to_string_lossy();
        crate::output(
            root,
            "git",
            &["worktree", "add", "-q", "--detach", &path, sha],
        )?;
    }
    let bin = built(root, &tree, bin, Some(&tree.join("target")), profile)?;
    Some(Revision {
        tree,
        bin,
        _lock: lock,
    })
}

/// Each row's least own and total time over `runs` runs of `bin perf FILE --by BY`, run in
/// `dir` (the checkout `bin` was built from, so it doesn't refuse as stale); or why it gave none:
/// the first line `bin` wrote to stderr.
fn timed(
    bin: &Path,
    dir: &Path,
    file: &Path,
    how: (&str, &[String]),
    runs: usize,
) -> Result<Rows, String> {
    let (by, run) = how;
    let mut rows = Rows::new();
    for _ in 0..runs {
        let out = Command::new(bin)
            .args([
                "perf",
                &file.to_string_lossy(),
                "--by",
                by,
                "--limit",
                "1000000",
            ])
            .args(run)
            .stdin(std::process::Stdio::null())
            .current_dir(dir)
            .output()
            .map_err(|e| format!("{}: {e}", bin.display()))?;
        let got = parse(&String::from_utf8_lossy(&out.stdout));
        if got.is_empty() {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err.lines().next().unwrap_or("nothing on stderr");
            return Err(format!("exit {:?}: {line}", out.status.code()));
        }
        for (k, (s, t)) in got {
            let r = rows.entry(k).or_insert((u64::MAX, u64::MAX));
            *r = (r.0.min(s), r.1.min(t));
        }
    }
    Ok(rows)
}

/// The `cpl-perf/1` records of `text`.
fn parse(text: &str) -> Rows {
    let mut rows = Rows::new();
    for line in text
        .lines()
        .filter(|l| l.contains("\"schema\":\"cpl-perf/1\""))
    {
        let s = |f: &str| field(line, f).unwrap_or_default();
        let n = |f: &str| s(f).parse().unwrap_or(0);
        rows.insert(
            (s("stage"), s("query"), s("key")),
            (n("self_us"), n("total_us")),
        );
    }
    rows
}

/// Field `name` of a flat JSON object: a string unescaped, a number or `null` (`""`) as text.
fn field(line: &str, name: &str) -> Option<String> {
    let at = line.find(&format!("\"{name}\":"))? + name.len() + 3;
    let rest = &line[at..];
    let Some(body) = rest.strip_prefix('"') else {
        let end = rest.find([',', '}']).unwrap_or(rest.len());
        return Some(rest[..end].trim().replace("null", ""));
    };
    let mut out = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            ('"', _) => return Some(out),
            (_, true) => match chars.next()? {
                'n' => out.push('\n'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                e => out.push(e),
            },
            (c, false) => out.push(c),
        }
    }
    None
}

/// One row of the comparison: its name, then base and new (self, total).
type Change = (String, String, String, (u64, u64), (u64, u64));

/// Every row in either build, the most own time gained first; a row one build lacks counts 0.
fn ranked(old: &Rows, new: &Rows) -> Vec<Change> {
    let keys: std::collections::BTreeSet<_> = old.keys().chain(new.keys()).collect();
    let mut out: Vec<Change> = (keys.into_iter())
        .map(|k| {
            let get = |r: &Rows| r.get(k).copied().unwrap_or((0, 0));
            (k.0.clone(), k.1.clone(), k.2.clone(), get(old), get(new))
        })
        .collect();
    let gain = |c: &Change| i128::from(c.4 .0) - i128::from(c.3 .0);
    out.sort_by(|a, b| {
        gain(b)
            .cmp(&gain(a))
            .then_with(|| (&a.0, &a.1, &a.2).cmp(&(&b.0, &b.1, &b.2)))
    });
    out
}

/// The narrower call after a diff whose biggest change is `top`: a slower run-time fn's
/// generated code, one query key's tree, or the keys behind a stage or query row.
fn next_hint(top: Option<&Change>, by: &str) -> String {
    match (top, by) {
        (Some((stage, _, key, ..)), "key") if stage == "run" => {
            format!(
                "cargo xtask code FILE --item '{key}': the slower fn's copies, checks and calls"
            )
        }
        (_, "key") => "--log 'query=trace@ITEM': one key's tree".into(),
        _ => "--by key: the keys behind each row".into(),
    }
}

fn print(rows: &[Change], sha: &str, by: &str, limit: usize, text: bool) {
    let q = |s: &str| match s {
        "" => "null".to_string(),
        s => format!("{s:?}"),
    };
    if !text {
        println!(
            "{{\"schema\":\"cpl-id/1\",\"base\":{},\"by\":{}}}",
            q(sha),
            q(by)
        );
    }
    for (stage, query, key, (bs, bt), (s, t)) in rows.iter().take(limit) {
        let d = i128::from(*s) - i128::from(*bs);
        match text {
            true => println!("{d:>+10}us self  {bs:>9} -> {s:>9}  {stage} {query} {key}"),
            false => println!(
                "{{\"schema\":\"cpl-perf-diff/1\",\"stage\":{},\"query\":{},\"key\":{},\"base_self_us\":{bs},\"self_us\":{s},\"delta_self_us\":{d},\"base_total_us\":{bt},\"total_us\":{t}}}",
                q(stage), q(query), q(key)
            ),
        }
    }
    let sum = |f: fn(&Change) -> u64| rows.iter().map(f).sum::<u64>();
    let (base, head) = (sum(|c| c.3 .0), sum(|c| c.4 .0));
    let shown = rows.len().min(limit);
    let next = next_hint(rows.first(), by);
    match text {
        true => println!("[end] {shown} records, {} dropped (limit {limit}) base_self_us={base} self_us={head} {next}", rows.len() - shown),
        false => println!(
            "{{\"schema\":\"cpl-end/1\",\"records\":{shown},\"dropped\":{},\"limit\":{limit},\"base_self_us\":{base},\"self_us\":{head},\"next\":{next:?}}}",
            rows.len() - shown
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revision_builds_read_the_selected_checkout() {
        use crate::land::tests::git;
        let root = std::env::temp_dir().join(format!("xtask-rev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        assert!(git(&root, &["init", "-q"]));
        let put = |name: &str, text: &str| crate::artifact::write(root.join(name), text).unwrap();
        put(
            "Cargo.toml",
            "[package]\nname='cpl-cases-bin'\nversion='0.1.0'\nedition='2021'\n",
        );
        put(
            "src/main.rs",
            r#"fn main() { print!("{}", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/value"))); }"#,
        );
        for value in ["first", "second"] {
            put("value", value);
            assert!(git(&root, &["add", "."]));
            assert!(git(&root, &["commit", "-q", "-m", value]));
        }
        let sha = |rev| crate::output(&root, "git", &["rev-parse", rev]).unwrap();
        for (rev, expected) in [("HEAD^", "first"), ("HEAD", "second"), ("HEAD^", "first")] {
            let build = rev_binary(&root, sha(rev).trim(), "cpl-cases-bin", None).unwrap();
            let lock = std::fs::File::open(root.join("target/rev-build.lock")).unwrap();
            assert!(matches!(
                lock.try_lock(),
                Err(std::fs::TryLockError::WouldBlock)
            ));
            let printed = crate::output(&build.tree, build.bin.to_str().unwrap(), &[]).unwrap();
            assert_eq!(printed, expected);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_profile_s_binary_is_in_its_own_folder() {
        assert_eq!(out_dir(None), "debug");
        assert_eq!(out_dir(Some(OPTIMIZED)), "ci");
        assert_eq!(out_dir(Some("release")), "release");
    }

    #[test]
    fn a_slower_run_fn_points_at_its_generated_code() {
        let row = |stage: &str| (stage.into(), "call".into(), "go".into(), (1, 1), (9, 9));
        let run: Change = row("run");
        assert!(next_hint(Some(&run), "key").contains("code FILE --item 'go'"));
        assert!(next_hint(Some(&row("check")), "key").contains("query=trace"));
        assert!(next_hint(None, "query").contains("--by key"));
    }

    #[test]
    fn a_row_that_got_slower_comes_first_and_escapes_read_back() {
        let line = |q: &str, k: &str, s: u64| {
            format!("{{\"schema\":\"cpl-perf/1\",\"stage\":\"check\",\"query\":\"{q}\",\"key\":{k},\"self_us\":{s},\"total_us\":{s},\"computes\":1,\"hits\":0}}")
        };
        let old = parse(&[line("a", "null", 50), line("b", "\"f \\\"x\\\"\"", 10)].join("\n"));
        let new = parse(
            &[
                line("a", "null", 40),
                line("b", "\"f \\\"x\\\"\"", 90),
                line("c", "null", 5),
            ]
            .join("\n"),
        );
        let order: Vec<(String, String)> =
            ranked(&old, &new).into_iter().map(|c| (c.1, c.2)).collect();
        let want =
            [("b", "f \"x\""), ("c", ""), ("a", "")].map(|(q, k)| (q.to_string(), k.to_string()));
        assert_eq!(order, want);
    }
}
