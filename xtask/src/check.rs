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
    gate(root, &with_includers(root, changed(root)))
}

/// The gate over `files`; arch runs on its own thread beside the build, which it doesn't read.
fn gate(root: &Path, files: &BTreeSet<String>) -> bool {
    let start = Instant::now();
    let ok = std::thread::scope(|s| {
        let arch = s.spawn(|| timed(|| crate::arch::check(root, None, true, false)));
        let mut ok = true;
        let rs: Vec<&str> = (files.iter())
            .filter(|f| f.ends_with(".rs") && root.join(f).is_file())
            .map(String::as_str)
            .collect();
        if !rs.is_empty() {
            let mut args = vec!["--check", "--edition", "2021"];
            args.extend(rs.iter().copied());
            ok &= step("rustfmt", || crate::run(root, "rustfmt", &args));
        }
        let touched = touched(root, files);
        if !touched.is_empty() {
            let mut args = vec!["clippy", "-q", "--all-targets"];
            for c in &touched {
                args.extend(["-p", c.as_str()]);
            }
            args.extend(["--", "-D", "warnings"]);
            ok &= step("clippy", || crate::run(root, "cargo", &args));
        }
        let crates = affected(root, files);
        if crates.is_empty() {
            eprintln!("check: no crate touched; tests skipped");
        } else {
            ok &= nextest(root, &crates);
        }
        let (arch_ok, took) = arch.join().unwrap_or((false, 0.0));
        report("arch (beside the rest)", arch_ok, took);
        ok && arch_ok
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
    if !step("warm-up", || gate(root, &files)) {
        return false;
    }
    let mut args = vec!["clean", "-q"];
    for c in COMPILER {
        args.extend(["-p", c]);
    }
    if !crate::run(root, "cargo", &args) {
        return false;
    }
    PHASES.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let start = Instant::now();
    let ok = gate(root, &files);
    let took = start.elapsed().as_secs_f64();
    let cores = std::thread::available_parallelism().map_or(8, |n| n.get()) as u64;
    let budget = (BUDGET_S * 8 / cores.min(8)) as f64;
    for (name, s) in PHASES.lock().unwrap_or_else(|e| e.into_inner()).iter() {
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
    nextest(root, &crates)
}

/// Each phase's name and seconds, in the order they ended, for `--wall`.
static PHASES: std::sync::Mutex<Vec<(String, f64)>> = std::sync::Mutex::new(Vec::new());

fn timed(f: impl FnOnce() -> bool) -> (bool, f64) {
    let t = Instant::now();
    let ok = f();
    (ok, t.elapsed().as_secs_f64())
}

fn report(name: &str, ok: bool, took: f64) {
    eprintln!(
        "<== {name}: {} ({took:.1}s)",
        if ok { "ok" } else { "FAILED" }
    );
    (PHASES.lock().unwrap_or_else(|e| e.into_inner())).push((name.to_string(), took));
}

fn step(name: &str, f: impl FnOnce() -> bool) -> bool {
    eprintln!("==> {name}");
    let (ok, took) = timed(f);
    report(name, ok, took);
    ok
}

/// `cpl-dev`'s unit tests share one warm std per process (`tests::warm`), so they run under
/// `cargo test`, one process; nextest's process per test would check std once per test.
const WARM: &str = "cpl-driver";

/// One cargo build of every test binary, so the compile spreads over all cores at once (two
/// builds, one for `cargo test` and one for nextest, ran their tails serially), then the runs.
fn nextest(root: &Path, crates: &BTreeSet<String>) -> bool {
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
    if !step("test build", || crate::run(root, "cargo", &build)) {
        return false;
    }
    let mut ok = true;
    if crates.contains(WARM) {
        let warm = ["test", "-q", "-p", WARM, "--lib", "--", "--skip", "slow_"];
        ok &= step("cpl-driver unit tests", || crate::run(root, "cargo", &warm));
    }
    args.extend(["--no-tests", "pass"]);
    ok & step("nextest", || crate::run(root, "cargo", &args))
}

/// Files changed in the worktree, staged, untracked, or committed but not on origin/main.
pub fn changed(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let runs: [&[&str]; 3] = [
        &["diff", "--name-only", "HEAD"],
        &["ls-files", "--others", "--exclude-standard"],
        &["diff", "--name-only", "origin/main...HEAD"],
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
fn with_includers(root: &Path, mut files: BTreeSet<String>) -> BTreeSet<String> {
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
/// crate is tested only when touched itself: its integration suites are nightly.yml's.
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
        if f.starts_with("std/") || f.starts_with("spec/conformance/") {
            hit.insert("cpl-driver".to_string());
        }
        if let Some((_, name)) = dirs.iter().find(|(d, _)| f.starts_with(d.as_str())) {
            hit.insert(name.clone());
        }
    }
    hit.remove("xtask");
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
    }

    #[test]
    fn a_path_include_names_the_shared_file_from_the_root() {
        let text = "#[cfg(test)]\n#[path = \"../../cpl-cases/src/run/cxx.rs\"]\nmod cxx;\n";
        let got = super::path_includes("crates/cpl-cpp/src/lib.rs", text);
        assert_eq!(got, ["crates/cpl-cases/src/run/cxx.rs"]);
        assert!(super::path_includes("a/b.rs", "mod x;\n").is_empty());
    }
}
