//! `cargo xtask check` and `cargo xtask test`: the local fast gate (handbook/design/v3/reference.md
//! R-L3). Tests run on the compiler crates the change reaches; tools' own suites run in nightly.yml.
use crate::ws;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

pub fn main(root: &Path, args: &[String]) -> bool {
    if args == ["--wall"] {
        return wall(root);
    }
    if args == ["--candidate"] || args == ["--candidate", "--land"] {
        return candidate(root, args.len() == 2).unwrap_or_else(|| {
            eprintln!("check: could not verify the candidate tree");
            false
        });
    }
    gate(
        &Phases::default(),
        root,
        &with_includers(root, changed(root)),
        None,
    )
}

// The hook and land run the candidate's own xtask. Always recheck history and policy.
fn candidate(root: &Path, land: bool) -> Option<bool> {
    let git = |args: &[&str]| crate::output(root, "git", args).map(|s| s.trim().to_owned());
    let base = git(&["merge-base", "origin/main", "HEAD"])?;
    let tree = git(&["write-tree"])?;
    let parent = git(&["rev-parse", if land { "HEAD^" } else { "HEAD" }])?;
    if !git(&["ls-files", "--others", "--exclude-standard"])?.is_empty() {
        eprintln!("check: unexpected untracked files in {}", root.display());
        return Some(false);
    }
    if land && (tree != git(&["rev-parse", "HEAD^{tree}"])? || !crate::land::subjects_ok(root)) {
        return Some(false);
    }
    let environment = format!(
        "{base} {}{}",
        crate::output(root, "rustc", &["-vV"])?,
        crate::output(root, "cargo", &["nextest", "--version"])?
    );
    let signature = format!("{tree} {parent} {environment}");
    let receipt = root.join("target/fast-check");
    let last = std::fs::read_to_string(&receipt).unwrap_or_default();
    let ok = if land && last == signature {
        eprintln!("check: reusing staged tests for {tree}");
        policy(root) && crate::arch::check(root, Some(&base), false, false)
    } else {
        let files = if land {
            staged_since(root, &base)?
        } else {
            unverified(root, &base, &last, &environment)?
        };
        let files = with_includers(root, files);
        gate(&Phases::default(), root, &files, Some(&base))
    };
    if !ok
        || !git(&["ls-files", "--others", "--exclude-standard"])?.is_empty()
        || tree != git(&["write-tree"])?
        || !crate::run(root, "git", &["diff", "--exit-code", "--stat"])
    {
        return Some(false);
    }
    if !land {
        crate::artifact::write(receipt, signature).ok()?;
    }
    Some(true)
}

/// The staged files no earlier hook run has checked: those changed since HEAD when the receipt
/// is HEAD's own tree on its parent, checked from the same base with the same toolchain, else
/// every file changed since `base`. An amended, merged, rebased or unhooked HEAD has no receipt.
fn unverified(root: &Path, base: &str, last: &str, environment: &str) -> Option<BTreeSet<String>> {
    let head = crate::output(root, "git", &["rev-parse", "HEAD^{tree}", "HEAD^@"])?;
    let head = head.split_whitespace().collect::<Vec<_>>().join(" ");
    if last == format!("{head} {environment}") {
        eprintln!("check: HEAD passed this gate; checking the files staged since");
        return staged_since(root, "HEAD");
    }
    staged_since(root, base)
}

fn staged_since(root: &Path, from: &str) -> Option<BTreeSet<String>> {
    let args = [
        "diff",
        "--cached",
        "--no-renames",
        "--name-only",
        "-z",
        from,
    ];
    let files = crate::output(root, "git", &args)?;
    Some(files.split_terminator('\0').map(String::from).collect())
}

fn policy(root: &Path) -> bool {
    crate::run(root, "python3", &["scripts/guard.py"])
        && crate::run(
            root,
            "python3",
            &[
                "-m",
                "unittest",
                "-q",
                "--buffer",
                "scripts/test_check_handbook.py",
                "scripts/test_justfile.py",
                "scripts/test_status.py",
            ],
        )
        && crate::run(root, "python3", &["scripts/skill-gen.py", "--drift"])
}

// Focused checks outside the affected packages, including the corpus
// harness excluded by the fast nextest profile.
fn focused_checks(root: &Path, files: &BTreeSet<String>) -> impl Iterator<Item = (String, String)> {
    crate::suites::reached(root, files)
        .into_iter()
        .filter(|(id, _)| {
            matches!(
                id.as_str(),
                "api.judge"
                    | "cases.cursor"
                    | "cases.storage-cost"
                    | "cases.rejections"
                    | "corpus.rejections"
                    | "cases.trait-bounds"
                    | "cases.laws"
                    | "cases.lending"
                    | "cases.rooted"
                    | "cases.editor"
                    | "cases.markers"
                    | "cases.unbuilt"
                    | "cases.registry-debt"
                    | "cpl-fmt.docs"
                    | "cpl-fmt.lexer"
                    | "site.doc-layout"
                    | "cases.models"
            )
        })
}

fn cases(
    phases: &Phases,
    root: &Path,
    files: &BTreeSet<String>,
    crates: &BTreeSet<String>,
    docs_only: bool,
) -> bool {
    // The rejection workers use private workspaces. Run them alongside the
    // other checks, keeping users of the case runner's output files serial.
    let (rejections, rest): (Vec<_>, Vec<_>) = focused_checks(root, files)
        .partition(|(id, _)| matches!(id.as_str(), "cases.rejections" | "corpus.rejections"));
    let run = |(id, cmd): (String, String)| {
        if docs_only && id != "site.doc-layout" {
            return true;
        }
        if (id == "api.judge" && crates.contains("cpl-api"))
            || (matches!(id.as_str(), "cpl-fmt.docs" | "cpl-fmt.lexer")
                && crates.contains("cpl-fmt"))
        {
            return true; // Already covered by the selected crate's unit tests.
        }
        if let Some(args) = cmd.strip_prefix("cargo xtask cases ") {
            let args: Vec<_> = args.split_whitespace().map(String::from).collect();
            return phases.step(&id, || crate::cases::run(root, &args, false));
        }
        let Some((program @ ("cargo" | "node"), args)) = cmd.split_once(' ') else {
            eprintln!("{id}: unsupported focused check: {cmd}");
            return false;
        };
        let args: Vec<_> = args.split_whitespace().collect();
        phases.step(&id, || crate::run(root, program, &args))
    };
    std::thread::scope(|s| {
        let guard = s.spawn(|| rejections.into_iter().all(run));
        let ok = rest.into_iter().all(run) && case_runs(phases, root, files, crates, docs_only);
        guard.join().unwrap_or(false) && ok
    })
}

fn case_runs(
    phases: &Phases,
    root: &Path,
    files: &BTreeSet<String>,
    crates: &BTreeSet<String>,
    docs_only: bool,
) -> bool {
    if !crates.contains("cpl-fmt")
        && files
            .iter()
            .any(|f| f.starts_with("std/") && f.ends_with(".cp"))
        && !phases.step("stdlib formatting", || {
            crate::run(
                root,
                "cargo",
                &["nextest", "run", "-p", "cpl-fmt", "--test", "std_clean"],
            )
        })
    {
        return false;
    }
    if docs_only {
        // Hover and completion transcripts include the text of std docs.
        return phases.step("LSP transcripts", || {
            crate::run(
                root,
                "cargo",
                &["nextest", "run", "-p", "cpl-lsp", "--test", "transcripts"],
            )
        });
    }
    let edited = files.iter().any(|f| {
        f.ends_with(".cp")
            && (f.starts_with("spec/conformance/")
                || f.starts_with("crates/cpl-driver/tests/programs/"))
    });
    if edited
        && !phases.step("changed cases", || {
            crate::cases::run(root, &["--changed".into(), "--cxx".into()], false)
        })
    {
        return false;
    }
    if !crates.contains("cpl-driver")
        && !crates.contains("cpl-cases-bin")
        && !crates.contains("cpl-cases")
    {
        return true;
    }
    let text = std::fs::read_to_string(root.join("tests/cxx-smoke.txt")).unwrap_or_default();
    let mut ids: Vec<String> = text.lines().map(String::from).collect();
    if ids.is_empty() {
        return false;
    }
    if files.iter().any(|f| f.starts_with("crates/cpl-cpp/")) {
        ids.push("--cxx".into());
    }
    phases.step("smoke cases", || crate::cases::run(root, &ids, false))
        && (!crates.contains("cpl-driver")
            || phases.step("work counters", || crate::work::main(root, &[])))
}

/// Existing cases can be fixtures of fast driver unit tests. New cases only
/// enter the corpus walks in CI. Keep the focused runs, smoke and counters
/// for them locally, including when their ledger rows are staged alongside.
fn new_cases_only(root: &Path, files: &BTreeSet<String>, base: Option<&str>) -> bool {
    let cases = files
        .iter()
        .map(String::as_str)
        .filter(|f| !matches!(*f, "tests/status.tsv" | "tests/instances.tsv"))
        .collect::<BTreeSet<_>>();
    if cases.is_empty()
        || cases
            .iter()
            .any(|f| !f.starts_with("spec/conformance/") || !f.ends_with(".cp"))
    {
        return false;
    }
    let Some(base) = base
        .map(str::to_owned)
        .or_else(|| crate::output(root, "git", &["merge-base", "origin/main", "HEAD"]))
    else {
        return false;
    };
    let args = [
        "ls-tree",
        "-rz",
        "--name-only",
        base.trim(),
        "--",
        "spec/conformance",
    ];
    crate::output(root, "git", &args).is_some_and(|names| {
        !names
            .split_terminator('\0')
            .any(|name| cases.contains(name))
    })
}

// Only replace existing doc comments in place. Keep the full gate for
// insertions and deletions, which can move diagnostic line numbers.
fn doc_replacements(before: &str, after: &str) -> bool {
    fn code(line: &str) -> &str {
        match line.split_once("/// ") {
            Some((indent, _)) if indent.trim_matches(' ').is_empty() => &line[..indent.len() + 4],
            _ => line,
        }
    }
    before.split('\n').map(code).eq(after.split('\n').map(code))
}

fn std_docs_only(root: &Path, files: &BTreeSet<String>, base: Option<&str>) -> bool {
    if files.is_empty()
        || !files
            .iter()
            .all(|f| f.starts_with("std/") && f.ends_with(".cp"))
    {
        return false;
    }
    let Some(base) = base
        .map(str::to_owned)
        .or_else(|| crate::output(root, "git", &["merge-base", "origin/main", "HEAD"]))
    else {
        return false;
    };
    files.iter().all(|file| {
        let old = crate::output(root, "git", &["show", &format!("{}:{file}", base.trim())]);
        let new = std::fs::read_to_string(root.join(file)).ok();
        old.zip(new).is_some_and(|(a, b)| doc_replacements(&a, &b))
    })
}

/// The gate over `files`; arch runs on its own thread beside the build, which it doesn't read.
fn gate(phases: &Phases, root: &Path, files: &BTreeSet<String>, base: Option<&str>) -> bool {
    let start = Instant::now();
    let ok = std::thread::scope(|s| {
        let arch = s.spawn(|| {
            phases.step("arch (beside the rest)", || {
                policy(root) && crate::arch::check(root, base, base.is_none(), false)
            })
        });
        let rs: Vec<&str> = (files.iter())
            .filter(|f| f.ends_with(".rs") && root.join(f).is_file())
            .map(String::as_str)
            .collect();
        if !rs.is_empty() {
            let mut args = vec!["--check", "--edition", "2021"];
            args.extend(rs.iter().copied());
            if !phases.step("rustfmt", || crate::run(root, "rustfmt", &args)) {
                return false;
            }
        }
        let touched = touched(root, files);
        if !touched.is_empty() {
            let mut args = vec!["clippy", "-q", "--all-targets"];
            for c in &touched {
                args.extend(["-p", c.as_str()]);
            }
            args.extend(["--", "-D", "warnings"]);
            if !phases.step("clippy", || crate::run(root, "cargo", &args)) {
                return false;
            }
        }
        let crates = affected(root, files);
        let docs_only = std_docs_only(root, files, base);
        let focused = || cases(phases, root, files, &crates, docs_only);
        let ok = if docs_only || new_cases_only(root, files, base) {
            focused()
        } else {
            fast_tests(phases, root, &crates, focused)
        };
        arch.join().unwrap_or(false) && ok
    });
    let took = start.elapsed().as_secs_f64();
    eprintln!(
        "check: {} in {took:.1}s (budget {BUDGET_S}s{})",
        if ok { "ok" } else { "FAILED" },
        if took > BUDGET_S as f64 {
            "; over budget: a scaffold bug, say so in the commit"
        } else {
            ""
        }
    );
    ok
}

/// `--wall` (check check.wall, nightly): the gate's worst warm case. After a warm-up run, every
/// compiler crate is rebuilt, as an edit to `cpl-base`'s API makes it, and the gate is timed
/// per phase against the budget, scaled from the 8 cores it is set for to this machine's.
fn wall(root: &Path) -> bool {
    let files: BTreeSet<String> = ["crates/cpl-base/src/lib.rs".to_string()].into();
    let warm = Phases::default();
    if !warm.step("warm-up", || gate(&warm, root, &files, None)) {
        return false;
    }
    let mut args = vec!["clean", "-q"];
    for c in COMPILER {
        args.extend(["-p", c]);
    }
    if !crate::run(root, "cargo", &args) {
        return false;
    }
    let phases = Phases::default();
    let start = Instant::now();
    let ok = gate(&phases, root, &files, None);
    let took = start.elapsed().as_secs_f64();
    let cores = std::thread::available_parallelism().map_or(8, |n| n.get()) as u64;
    let budget = (BUDGET_S * 8 / cores.min(8)) as f64;
    for (name, s, _) in phases.0.into_inner().unwrap() {
        eprintln!("wall: {name:<24}{s:>6.1}s");
    }
    eprintln!(
        "wall: the gate's worst warm case took {took:.1}s; budget {budget:.0}s on {cores} cores"
    );
    ok && took <= budget
}

/// R-L3's budget for a warm `cargo xtask check`.
const BUDGET_S: u64 = 60;

pub fn test_main(root: &Path, args: &[String]) -> bool {
    let crates: BTreeSet<String> = if args.is_empty() {
        affected(root, &changed(root))
    } else if args == ["--all"] {
        (ws::crates(root).into_values())
            .map(|c| c.name)
            .filter(|n| all_tested(n))
            .collect()
    } else {
        args.iter().cloned().collect()
    };
    if crates.is_empty() {
        eprintln!("test: no crate touched");
        return true;
    }
    nextest(&Phases::default(), root, &crates, || true)
}

/// Completed steps for one invocation, including the timings for --wall.
/// Let concurrent steps finish but start no more after a failure.
#[derive(Default)]
struct Phases(std::sync::Mutex<Vec<(String, f64, bool)>>);

impl Phases {
    fn step(&self, name: &str, f: impl FnOnce() -> bool) -> bool {
        if self.0.lock().unwrap().iter().any(|(_, _, ok)| !ok) {
            return false;
        }
        eprintln!("==> {name}");
        let start = Instant::now();
        let ok = f();
        let took = start.elapsed().as_secs_f64();
        self.0.lock().unwrap().push((name.to_owned(), took, ok));
        eprintln!(
            "<== {name}: {} ({took:.1}s)",
            if ok { "ok" } else { "FAILED" }
        );
        ok
    }
}

// Run each of these libraries in one process so its tests can fork a
// shared std. Integration tests, including LSP transcripts, stay in nextest.
const WARM_LIBS: [&str; 3] = ["cpl-driver", "cpl-api", "cpl-lsp"];

fn fast_tests(
    phases: &Phases,
    root: &Path,
    crates: &BTreeSet<String>,
    cases: impl FnOnce() -> bool,
) -> bool {
    // The fast profile filters out every corpus binary *after* cargo links them.
    // cases() builds the specific harnesses it needs, even on fixture-only edits.
    let mut packages = crates.clone();
    packages.remove("cpl-cases-bin");
    if packages.is_empty() {
        return cases();
    }
    nextest(phases, root, &packages, cases)
}

/// One cargo build of every test binary, so the compile spreads over all cores at once (two
/// builds, one for `cargo test` and one for nextest, ran their tails serially), then the runs.
fn nextest(
    phases: &Phases,
    root: &Path,
    crates: &BTreeSet<String>,
    after_tests: impl FnOnce() -> bool,
) -> bool {
    eprintln!(
        "tests: {}",
        crates.iter().cloned().collect::<Vec<_>>().join(" ")
    );
    let mut args = vec!["nextest", "run", "--profile", "fast"];
    for c in crates {
        args.push("-p");
        args.push(c);
    }
    let mut build = args.clone();
    build.push("--no-run");
    if !phases.step("test build", || crate::run(root, "cargo", &build)) {
        return false;
    }
    args.extend(["--no-tests", "pass"]);
    let mut units = vec!["test", "-q", "--lib"];
    let mut shared = Vec::new();
    for name in WARM_LIBS {
        if crates.contains(name) {
            units.extend(["-p", name]);
            shared.push(format!("binary_id(={name})"));
        }
    }
    if shared.is_empty() {
        return phases.step("nextest", || crate::run(root, "cargo", &args)) && after_tests();
    }
    let filter = format!("not ({})", shared.join(" or "));
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let jobs = (cores / 2).max(1).to_string();
    args.extend(["-j", &jobs, "-E", &filter]);
    let threads = format!("--test-threads={}", cores.saturating_sub(1).max(1));
    units.extend(["--", &threads, "--skip", "slow_"]);
    std::thread::scope(|s| {
        let units = s.spawn(|| {
            phases.step("shared std unit tests", || {
                crate::run(root, "cargo", &units)
            })
        });
        let ok = phases.step("nextest", || crate::run(root, "cargo", &args)) && after_tests();
        units.join().unwrap_or(false) && ok
    })
}

/// Files changed in the worktree, staged, untracked, or committed but not on origin/main.
pub fn changed(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let runs: [&[&str]; 3] = [
        &["diff", "--no-renames", "--name-only", "HEAD"],
        &["ls-files", "--others", "--exclude-standard"],
        &["diff", "--no-renames", "--name-only", "origin/main...HEAD"],
    ];
    for args in runs {
        if let Some(s) = crate::output(root, "git", args) {
            out.extend(s.lines().map(str::to_string));
        }
    }
    out
}

/// The crates `cargo xtask test --all` tests: the compiler, the tools over it, xtask, and the
/// case runner's library (`cpl-cases-bin`'s tests walk the corpus; CI runs them on their own).
pub fn all_tested(name: &str) -> bool {
    compiler(name) || TOOLS.contains(&name) || name == "xtask" || name == "cpl-cases"
}

/// The tool crates over the driver whose own tests `cargo xtask test --all` runs; `cpl-wasm`
/// has its own smoke suite.
const TOOLS: [&str; 6] = [
    "cpl-diag", "cpl-json", "cpl-fmt", "cpl-api", "cpl-lsp", "cpl-cli",
];

/// The compiler crates, the driver and every stage under it (plan/next/architecture.md): the
/// ones a change's tests follow through dependents.
pub const COMPILER: [&str; 17] = [
    "cpl-persist",
    "cpl-base",
    "cpl-ty",
    "cpl-ops",
    "cpl-db",
    "cpl-syntax",
    "cpl-items",
    "cpl-check",
    "cpl-own",
    "cpl-ir",
    "cpl-lower",
    "cpl-link",
    "cpl-opt",
    "cpl-interp",
    "cpl-engine",
    "cpl-cpp",
    "cpl-driver",
];

/// Whether `name` is one of the [`COMPILER`] crates.
pub fn compiler(name: &str) -> bool {
    COMPILER.contains(&name)
}

/// `files` plus each crate file that pulls one of them in with `#[path = ...]`, so a change to
/// a shared source also lints and tests the crates that compile it.
pub fn with_includers(root: &Path, mut files: BTreeSet<String>) -> BTreeSet<String> {
    let mut more = Vec::new();
    for c in ws::crates(root).values() {
        for f in ws::tree(&c.dir, "rs", &[]) {
            let rel = f.strip_prefix(root).unwrap_or(&f).display().to_string();
            let text = std::fs::read_to_string(&f).unwrap_or_default();
            if path_includes(&rel, &text).iter().any(|i| files.contains(i)) {
                more.push(rel);
            }
        }
    }
    files.extend(more);
    files
}

/// The files `text` (at `rel`) names in `#[path = "..."]`, relative to the repo root.
fn path_includes(rel: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for l in text.lines() {
        let Some(p) = l.trim().strip_prefix("#[path = \"") else {
            continue;
        };
        let Some(p) = p.strip_suffix("\"]") else {
            continue;
        };
        let mut parts: Vec<&str> = rel.split('/').collect();
        parts.pop();
        for seg in p.split('/') {
            match seg {
                ".." => {
                    parts.pop();
                }
                "." => {}
                s => parts.push(s),
            }
        }
        out.push(parts.join("/"));
    }
    out
}

/// The crates whose code `files` touch directly.
pub(crate) fn touched(root: &Path, files: &BTreeSet<String>) -> BTreeSet<String> {
    let crates = ws::crates(root);
    let mut out = BTreeSet::new();
    for c in crates.values() {
        let rel = c
            .dir
            .strip_prefix(root)
            .unwrap_or(&c.dir)
            .display()
            .to_string();
        if files.iter().any(|f| f.starts_with(&format!("{rel}/"))) {
            out.insert(c.name.clone());
        }
    }
    out
}

/// Whether `f` is a root build input every crate is built under: the workspace manifest and
/// lock, the toolchain, cargo's config or the crate edges.
fn root_input(f: &str) -> bool {
    const ROOT: [&str; 5] = [
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "rust-toolchain",
        "arch.toml",
    ];
    ROOT.contains(&f) || f.starts_with(".cargo/")
}

/// The crates whose code `files` touch, and every compiler crate that depends on them; every
/// crate `test --all` tests when a [`root_input`] changed. Otherwise a tool
/// crate is tested on direct edits and the runtime inputs below.
pub fn affected(root: &Path, files: &BTreeSet<String>) -> BTreeSet<String> {
    let crates = ws::crates(root);
    let mut dirs: BTreeMap<String, String> = BTreeMap::new();
    for c in crates.values() {
        let rel = c
            .dir
            .strip_prefix(root)
            .unwrap_or(&c.dir)
            .display()
            .to_string();
        dirs.insert(format!("{rel}/"), c.name.clone());
    }
    if files.iter().any(|f| root_input(f)) {
        return (crates.into_values())
            .map(|c| c.name)
            .filter(|n| all_tested(n))
            .collect();
    }
    let mut hit = BTreeSet::new();
    for f in files {
        // The reachability tests read the registry at runtime.
        if f == crate::suites::SUITES {
            hit.insert("xtask".to_string());
        }
        // Any std module can add a method to a recorded completion list
        // through a blanket impl, even when the transcript never names it.
        if f.starts_with("tests/transcripts/")
            || f.starts_with("crates/cpl-api/src/")
            || f.starts_with("crates/cpl-ide/src/")
            || (f.starts_with("std/") && f.ends_with(".cp"))
        {
            hit.insert("cpl-lsp".to_string());
        }
        if f.starts_with("std/") || f.starts_with("spec/conformance/") {
            hit.insert("cpl-driver".to_string());
        }
        if let Some((_, name)) = dirs.iter().find(|(d, _)| f.starts_with(d.as_str())) {
            hit.insert(name.clone());
        }
    }
    loop {
        let more: Vec<String> = (crates.values())
            .filter(|c| !hit.contains(&c.name) && compiler(&c.name))
            .filter(|c| c.deps.iter().chain(&c.dev_deps).any(|d| hit.contains(d)))
            .map(|c| c.name.clone())
            .collect();
        if more.is_empty() {
            return hit;
        }
        hit.extend(more);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    /// A receipt skips earlier commits' files only when it is for exactly HEAD: the tree the
    /// hook checked, on the same parent, from the same base, with the same toolchain.
    #[test]
    fn only_a_receipt_for_head_narrows_the_gate_to_the_staged_delta() {
        let dir = std::env::temp_dir().join(format!("xtask-receipt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        let put = |path: &str, text: &str| {
            crate::artifact::write(dir.join(path), text).unwrap();
            git(&["add", path]);
        };
        let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>();
        git(&["init", "-q"]);
        put("old.rs", "0\n");
        git(&["commit", "-qm", "base"]);
        let base = git(&["rev-parse", "HEAD"]);
        put("compiler.rs", "1\n");
        let tree = git(&["write-tree"]);
        git(&["commit", "-qm", "compiler"]);
        put("notes.md", "2\n");
        let env = format!("{base} toolchain");
        let scope = |last: &str, env: &str| super::unverified(&dir, &base, last, env).unwrap();
        let receipt = format!("{tree} {base} {env}");
        assert_eq!(scope(&receipt, &env), set(&["notes.md"]));
        let all = set(&["compiler.rs", "notes.md"]);
        assert_eq!(scope("", &env), all);
        // The receipt of the tree about to be committed says nothing about HEAD.
        let staged = git(&["write-tree"]);
        assert_eq!(scope(&format!("{staged} {base} {env}"), &env), all);
        assert_eq!(scope(&receipt, &format!("{base} newer toolchain")), all);
        assert_eq!(scope(&format!("{tree} {tree} {env}"), &env), all);
        // An amended HEAD was not checked, though its parent and base are the same.
        git(&["reset", "-q", "--soft", "HEAD^"]);
        put("compiler.rs", "3\n");
        git(&["commit", "-qm", "amended"]);
        put("later.md", "4\n");
        assert_eq!(
            scope(&receipt, &env),
            set(&["compiler.rs", "later.md", "notes.md"])
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_in_place_doc_replacements_skip_std_behavior_tests() {
        let before = "    /// example: x\n    pub fn f(): pass\n";
        assert!(super::doc_replacements(
            before,
            &before.replace(": x", ": y")
        ));
        for after in [
            before.replace("pass", "return"),
            before.replace("///", "//"),
            before.replace("    ///", "///"),
            before.replace("x\n", "x\n    /// more\n"),
            before.lines().next().unwrap().to_string(),
        ] {
            assert!(!super::doc_replacements(before, &after));
        }
    }

    #[test]
    fn a_root_build_input_tests_every_crate() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap();
        let all: BTreeSet<String> = (crate::ws::crates(root).into_values())
            .map(|c| c.name)
            .filter(|n| super::all_tested(n))
            .collect();
        assert!(all.contains("cpl-lsp") && all.contains("xtask") && all.contains("cpl-base"));
        for f in [
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo/config.toml",
            "arch.toml",
        ] {
            let files = BTreeSet::from([f.to_string()]);
            assert_eq!(super::affected(root, &files), all, "{f}");
        }
        let one = BTreeSet::from(["crates/cpl-lsp/src/lib.rs".to_string()]);
        assert_eq!(
            super::affected(root, &one),
            BTreeSet::from(["cpl-lsp".to_string()])
        );
        let doc = BTreeSet::from(["handbook/README.md".to_string()]);
        assert!(super::affected(root, &doc).is_empty());
        let registry = BTreeSet::from([crate::suites::SUITES.to_string()]);
        assert_eq!(
            super::affected(root, &registry),
            BTreeSet::from(["xtask".to_string()])
        );
        let std = BTreeSet::from(["std/seq.cp".to_string()]);
        assert!(crate::suites::reached(root, &std)
            .iter()
            .any(|(id, _)| id == "cpl-fmt.std-clean"));
    }

    #[test]
    fn transcript_replay_follows_the_api_and_its_fixtures() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap();
        for file in [
            "crates/cpl-api/src/run.rs",
            "crates/cpl-ide/src/complete.rs",
            "tests/transcripts/run/run.out",
            "tests/transcripts/language/hover.jsonl",
            "std/graph.cp",
            "std/math.cp",
            "std/ops.cp",
            "std/seq.cp",
            "std/strings.cp",
        ] {
            let files = BTreeSet::from([file.to_string()]);
            assert!(super::affected(root, &files).contains("cpl-lsp"), "{file}");
        }
    }

    #[test]
    fn an_arch_failure_during_the_build_stops_the_test_run() {
        let phases = super::Phases::default();
        assert!(phases.step("build", || {
            assert!(!phases.step("arch", || false));
            true
        }));
        assert!(!phases.step("test", || panic!("started tests after arch failed")));
        assert!(super::Phases::default().step("retry", || true));
    }

    #[test]
    fn only_new_cases_can_skip_the_driver_unit_build() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap();
        let new = "spec/conformance/core-06/new-case-for-the-hook.cp";
        let fixture = "spec/conformance/core-08/fn-given-its-own-domain-is-refused.cp";
        let only = |files: &[&str]| {
            let paths = files.iter().map(|s| s.to_string()).collect();
            super::new_cases_only(root, &paths, Some("HEAD"))
        };
        assert!(only(&[new, "tests/status.tsv", "tests/instances.tsv"]));
        assert!(!only(&[new, fixture]));
        assert!(!only(&[new, "crates/cpl-driver/src/lib.rs"]));
        assert!(!only(&[new, "std/seq.cp"]));
        assert!(!only(&["tests/status.tsv"]));
    }

    #[test]
    fn harness_only_edits_still_run_the_focused_checks() {
        let root = std::path::Path::new("unused");
        let crates = BTreeSet::from(["cpl-cases-bin".to_string()]);
        let mut ran = false;
        let ok = super::fast_tests(&super::Phases::default(), root, &crates, || {
            ran = true;
            false
        });
        assert!(ran && !ok);
    }

    #[test]
    fn edits_reach_the_focused_checks() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap();
        let checks = |file: &str| {
            super::focused_checks(root, &BTreeSet::from([file.to_string()]))
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            checks("crates/cpl-check/src/call.rs"),
            [
                "cases.rejections",
                "corpus.rejections",
                "cases.markers",
                "cases.unbuilt",
                "cases.registry-debt"
            ]
        );
        assert_eq!(
            checks("crates/cpl-syntax/src/parser.rs"),
            ["cases.cursor", "cases.markers", "cases.registry-debt"]
        );
        assert_eq!(
            checks("crates/cpl-syntax/src/lexer.rs"),
            [
                "cases.cursor",
                "cases.markers",
                "cases.registry-debt",
                "cpl-fmt.lexer"
            ]
        );
        assert_eq!(
            checks("crates/cpl-own/src/check/conflicts/debug.rs"),
            [
                "cases.storage-cost",
                "cases.rejections",
                "corpus.rejections",
                "cases.lending",
                "cases.registry-debt"
            ]
        );
        assert_eq!(
            checks("crates/cpl-items/src/decls/impls/agree.rs"),
            ["cases.trait-bounds", "cases.markers", "cases.registry-debt"]
        );
        for path in [
            "crates/cpl-check/src/fold.rs",
            "crates/cpl-check/src/from_op.rs",
            "std/algebra.cp",
            "std/segtree.cp",
            "std/domains.cp",
            "std/show.cp",
        ] {
            assert!(checks(path).iter().any(|id| id == "cases.trait-bounds"));
        }
        for path in [
            "std/laws.cp",
            "std/algebra.cp",
            "std/segtree.cp",
            "crates/cpl-items/src/laws.rs",
            "crates/cpl-check/src/laws.rs",
        ] {
            assert!(checks(path).iter().any(|id| id == "cases.laws"), "{path}");
        }
        assert_eq!(checks("tests/debt.toml"), ["cases.registry-debt"]);
        for path in [
            "corpus/problems/cf2115f1/port.cp",
            "corpus/problems/cf2115f1/dream.cp",
        ] {
            assert!(checks(path).iter().any(|id| id == "corpus.rejections"));
        }
        for source in [
            "crates/cpl-check/src/targs.rs",
            "crates/cpl-check/src/members.rs",
            "crates/cpl-items/src/decls/build.rs",
        ] {
            assert!(
                checks(source).iter().any(|id| id == "cases.cursor"),
                "{source}"
            );
        }
        assert_eq!(checks("crates/cpl-ide/src/complete.rs"), ["cases.cursor"]);
        assert_eq!(
            checks("std/tree.cp"),
            [
                "cases.storage-cost",
                "cases.rooted",
                "site.doc-layout",
                "cases.models"
            ]
        );
        assert_eq!(
            checks("std/math.cp"),
            ["cases.storage-cost", "site.doc-layout", "cases.models"]
        );
        assert_eq!(checks("web/doc-layout-gaps.tsv"), ["site.doc-layout"]);
        for doc in [
            "README.md",
            "handbook/README.md",
            "spec/core/types.md",
            "docs/example.md",
            "std/README.md",
            "web/content/docs/guides/stress.mdx",
        ] {
            assert!(checks(doc).iter().any(|id| id == "cpl-fmt.docs"), "{doc}");
        }
        assert!(checks("web/lib/search-client.ts").is_empty());
        assert_eq!(checks("tests/editor/complete/types.cp"), ["cases.cursor"]);
        assert_eq!(checks("spec/conformance/core-06/a.cp"), ["cases.editor"]);
        assert_eq!(
            checks("crates/cpl-driver/tests/programs/a.cp"),
            ["cases.editor"]
        );
        assert!(checks("tests/status.tsv").is_empty());
        assert_eq!(
            checks("crates/cpl-cases-bin/tests/check/scenarios/s01-unclosed-push.cp"),
            ["cases.markers"]
        );
        assert_eq!(
            checks("crates/cpl-cpp/src/lib.rs"),
            ["api.judge", "cases.storage-cost"]
        );
        assert_eq!(
            checks("crates/cpl-opt/src/borrow.rs"),
            ["cases.storage-cost"]
        );
    }

    #[test]
    fn a_path_include_names_the_shared_file_from_the_root() {
        let text = "#[cfg(test)]\n#[path = \"../../cpl-cases/src/run/cxx.rs\"]\nmod cxx;\n";
        let got = super::path_includes("crates/cpl-cpp/src/lib.rs", text);
        assert_eq!(got, ["crates/cpl-cases/src/run/cxx.rs"]);
        assert!(super::path_includes("a/b.rs", "mod x;\n").is_empty());
    }
}
