//! The one runner: every case through `cpl-harness` and its workers, each judged against
//! its header into rows of `tests/status.tsv` (plan/next/design/testing.md). [`init`] names the
//! binaries and the checkout once per process; everything after reads that [`Config`].

pub mod cache;
pub mod cxx;
mod focused;
pub mod front;
use focused::focused_line;
pub use focused::{focused, FOCUSED};
mod copies;
mod judge;
mod lsp;
pub mod parallel;
mod proc;
mod same_build;
pub mod storage;
pub use same_build::same_build;
mod worker;

pub use judge::*;
pub use proc::*;
pub use worker::*;

use crate::{discover, status};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

/// What every run reads: the checkout, the binaries under test, and what it is asked to do.
#[derive(Clone, Debug)]
pub struct Config {
    /// The repository root, absolute.
    pub root: PathBuf,
    /// The `cpl-harness` under test, built from this checkout's sources ([`init`] checks).
    pub bin: PathBuf,
    /// A full run (`CPL_NEXT_CXX`): also build and run each case's C++ under the sanitizers, and
    /// compare the forms' traced event streams.
    pub cxx: bool,
    /// Reuse runs kept under the runtime's source hash (`CPL_NEXT_KEEP`).
    pub keep: bool,
    /// Reuse verdicts kept under the build they depend on ([`cache`]); `cpl-cases --fresh`
    /// turns it off.
    pub cache: bool,
}

static CONFIG: OnceLock<Config> = OnceLock::new();

/// Sets the process's [`Config`]; a later call with another one panics, so no run reads two.
/// It panics too when the binary was built from other sources than the checkout's.
pub fn init(config: Config) {
    let set = CONFIG.get_or_init(|| {
        same_build(&config.bin, &config.root).unwrap_or_else(|e| panic!("{e}"));
        config.clone()
    });
    assert_eq!(
        set.root, config.root,
        "cpl_cases::run::init twice, differently"
    );
    assert_eq!(
        (&set.bin, set.cxx, set.keep, set.cache),
        (&config.bin, config.cxx, config.keep, config.cache),
        "cpl_cases::run::init twice, differently"
    );
}

pub fn cfg() -> &'static Config {
    CONFIG
        .get()
        .expect("cpl_cases::run::init names the binaries first")
}

/// Which cases a [`record`] runs, and whether it writes every row.
#[derive(Clone, Debug, Default)]
pub struct Record {
    /// Ids containing any of these comma-separated parts (`CPL_NEXT_ONLY`), else every case.
    pub only: Option<String>,
    /// Exactly these ids (`CPL_NEXT_CASES`).
    pub listed: Option<BTreeSet<String>>,
    /// Shard `i` of `n` (`CPL_NEXT_SHARD`).
    pub shard: Option<(u64, u64)>,
    pub ledger: crate::Ledger,
    /// The pinned corpus ([`FOCUSED`]): an over-budget run fails (check bench.focused-front).
    pub focused: bool,
}

/// Every case's verdict, from the repository root (`support/status.rs`).
pub const STATUS: &str = "tests/status.tsv";
pub const LIMIT: Duration = Duration::from_secs(10);
/// A tool test's limit on a compile or run it only reads: no case's time is judged there, so it
/// is wide enough that a loaded machine doesn't cut a run short.
pub const TOOL_LIMIT: Duration = Duration::from_secs(120);
pub const CXX_FLAGS: [&str; 8] = [
    "-std=c++17",
    "-O1",
    "-g",
    "-fsanitize=address,undefined",
    "-fno-sanitize-recover=undefined",
    "-w",
    "-pthread",
    "-x",
];

/// A misplaced case's `cpl-finding` row: its id and what is wrong, without the diagnostic,
/// whose wording a land may change without moving the case.
pub fn finding(misplaced: &str) -> String {
    let (id, rest) = misplaced.split_once(": ").unwrap_or((misplaced, ""));
    let kind = rest.split([':', '(']).next().unwrap_or(rest).trim();
    format!("cpl-finding: every_case_has_its_recorded_status {id} {kind} +1")
}

/// Every case by id: the conformance suite's and cpl-driver's own, sorted.
pub fn all_cases(root: &Path) -> Vec<(String, PathBuf)> {
    let here = root.join("crates/cpl-driver");
    let mut cases: Vec<(String, PathBuf)> = discover(root, None)
        .into_iter()
        .map(|c| (c.id, c.path))
        .collect();
    let own = here.join("tests/programs");
    for e in std::fs::read_dir(&own).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_some_and(|x| x == "cp") {
            cases.push((
                format!("next/{}", path.file_name().unwrap().to_str().unwrap()),
                path,
            ));
        }
    }
    cases.sort();
    cases
}

// A recorded interpreter timeout can coexist with a passing engine or C++
// verdict. Decide whether to retry on the row that timed out under load.
fn lost_pass(listed: &status::Rows, id: &str, rows: &[Said]) -> bool {
    rows.iter().any(|row| {
        row.verdict == "timeout"
            && listed
                .get(&status::Key::new(id, row.stage, row.config))
                .is_some_and(|held| held.verdict == "pass")
    })
}

#[test]
fn a_known_interpreter_timeout_does_not_hide_an_engine_load_timeout() {
    let listed = status::Rows::from([
        (
            status::Key::new("x", "check", "next"),
            status::Row::new("timeout", ""),
        ),
        (
            status::Key::new("x", "run", "engine"),
            status::Row::new("pass", ""),
        ),
    ]);
    let timed = check("timeout", String::new());
    let engine = |v| run("engine", v, String::new());
    assert!(lost_pass(&listed, "x", &[timed.clone(), engine("timeout")]));
    assert!(!lost_pass(&listed, "x", &[timed.clone(), engine("pass")]));
    assert!(!lost_pass(&listed, "x", &[timed, engine("split")]));
}

/// Each case's verdict and how long it took, the cases the last full run timed slowest (else
/// those [`crate::shard::COSTS`] says cost most) started first, so no slow case is left running
/// alone at the end.
pub fn longest_first(root: &Path, cases: &[(String, PathBuf)]) -> Vec<(Vec<Said>, Duration)> {
    let last =
        std::fs::read_to_string(root.join("target/cpl-driver/times.tsv")).unwrap_or_default();
    let fail = |e: String| panic!("{e}");
    let last = crate::shard::parse_times(&last)
        .unwrap_or_else(|e| fail(format!("target/cpl-driver/times.tsv: {e}")));
    let costs = crate::shard::read_costs(root).unwrap_or_else(fail);
    let took = |id: &str| last.get(id).or(costs.get(id)).copied().unwrap_or(0);
    let mut order: Vec<usize> = (0..cases.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(took(&cases[i].0)));
    let ran = parallel::parallel(&order, |&i| {
        let started = std::time::Instant::now();
        let rows = cache::rows(&cases[i].1, || rows_within(&cases[i].1, None));
        (rows, started.elapsed())
    });
    let mut verdicts: Vec<_> = order.into_iter().zip(ran).collect();
    verdicts.sort_by_key(|(i, _)| *i);
    // A listed pass that timed out under a full machine's load gets one run alone, so a
    // load timeout is not a lost pass; a real timeout times out again.
    let listed = status::read(&root.join(STATUS));
    for (i, v) in &mut verdicts {
        let (id, path) = &cases[*i];
        if lost_pass(&listed, id, &v.0) {
            let started = std::time::Instant::now();
            let rows = rows_within(path, None);
            if !lost_pass(&listed, id, &rows) {
                let now = rows.iter().map(|r| r.verdict).collect::<Vec<_>>().join(",");
                let line = crate::health::flaky(id, "load", "timeout", &now);
                LOAD_FLAKY.lock().unwrap().push(line);
            }
            *v = (rows, v.1 + started.elapsed());
        }
    }
    let mut slow: Vec<_> = (verdicts.iter())
        .filter(|(_, v)| v.1 > LIMIT)
        .map(|(i, v)| (v.1, &cases[*i].0))
        .collect();
    slow.sort_by(|a, b| b.cmp(a));
    for (took, id) in slow.iter().take(10) {
        say(&format!("slowest: {id} took {took:.1?}"));
    }
    verdicts.into_iter().map(|(_, v)| v).collect()
}

/// The refused cases grouped by what refused them, largest group first: the order the
/// missing mechanisms are built in. A cause is its message with places in the program and
/// quoted names taken out, so `unknown name `V`` and `unknown name `W`` are one cause; a
/// place in a library keeps its module.
pub fn queue(refused: &str) -> String {
    let mut by: BTreeMap<String, usize> = BTreeMap::new();
    for line in refused.lines() {
        let detail = line.split_once('\t').map_or("", |(_, d)| d);
        let mut cause = String::new();
        let mut quoted = false;
        for part in detail.split('`') {
            cause += if quoted { "`_`" } else { part };
            quoted = !quoted;
        }
        let cause: Vec<&str> = cause
            .split_whitespace()
            .filter_map(|w| match place_file(w) {
                Some("program") => None,
                Some(file) => Some(file),
                None => Some(w),
            })
            .filter(|w| !w.chars().all(|c| c.is_ascii_digit() || c == ':'))
            .collect();
        *by.entry(cause.join(" ")).or_default() += 1;
    }
    let mut by: Vec<(String, usize)> = by.into_iter().collect();
    by.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    by.iter().map(|(c, n)| format!("{n:5} {c}\n")).collect()
}

/// Runs the cases `r` picks, records their rows in [`STATUS`] (better rows, and with `bless`
/// every row) and writes what it found to `target/cpl-driver/`: an error lists the rows that got
/// worse than the status file says.
pub fn record(r: &Record) -> Result<(), String> {
    let started = std::time::Instant::now();
    let root = cfg().root.as_path();
    let all = all_cases(root);
    let mut cases = all.clone();
    let listed = r.listed.as_ref();
    let only = r.only.clone().or(listed.map(|_| String::new()));
    if let Some(ids) = listed {
        cases.retain(|(id, _)| ids.contains(id));
    }
    if let Some(only) = &r.only {
        cases.retain(|(id, _)| only.split(',').any(|part| id.contains(part)));
    } else if listed.is_none() && cases.len() <= 4000 {
        return Err(format!(
            "only {} cases: the conformance suite was not found",
            cases.len()
        ));
    }
    let shard = r.shard;
    let mine = crate::shard::picker(root, shard)?;
    cases.retain(|(id, _)| mine(id));
    let verdicts = longest_first(root, &cases);

    let typed = ERROR_TYPED.lock().unwrap().clone();
    let is_typed = |p: &Path| typed.contains(&fnv(&std::fs::read(p).unwrap_or_default()));
    let mut got = status::Rows::new();
    let mut origins = String::new();
    let mut refused = String::new();
    // Notes name files relative to the repository, so the status file reads the same on every machine.
    let prefix = format!(
        "{}/",
        root.canonicalize().unwrap_or(root.to_path_buf()).display()
    );
    for ((id, path), (rows, _)) in cases.iter().zip(&verdicts) {
        for said in rows {
            let verdict = match said.verdict {
                // An instance holding an error type: the checker should have refused or resolved it.
                "pass" if said.stage == "check" && is_typed(path) => "error-typed",
                "refused" | "masked" | "too-deep" => {
                    refused += &format!("{id}\t{}\n", said.detail);
                    "unbuilt"
                }
                v => v,
            };
            if !said.origin.is_empty() {
                let (s, c, o) = (said.stage, said.config, &said.origin);
                origins += &format!("{id}\t{s}\t{c}\t{o}\n");
            }
            let key = status::Key::new(id, said.stage, said.config);
            got.insert(
                key,
                status::Row::new(verdict, &said.detail.replace(&prefix, "")),
            );
        }
    }
    let found = root.join(match (&only, shard) {
        (Some(_), _) => "target/cpl-driver/only".to_string(),
        (None, Some((i, n))) => format!("target/cpl-driver/shard-{i}-of-{n}"),
        (None, None) => "target/cpl-driver".to_string(),
    });
    std::fs::create_dir_all(&found).unwrap();
    let queue = queue(&refused);
    let mut times: Vec<(&str, u128)> = (cases.iter().zip(&verdicts))
        .map(|((id, _), (_, took))| (id.as_str(), took.as_millis()))
        .collect();
    times.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let times: String = times
        .iter()
        .map(|(id, ms)| format!("{id}\t{ms}\n"))
        .collect();
    if KEEP.is_some() {
        let kept = KEPT.lock().unwrap().clone();
        let kept: String = (cases.iter())
            .filter(|(_, p)| kept.contains(&fnv(&std::fs::read(p).unwrap_or_default())))
            .map(|(id, _)| format!("{id}\n"))
            .collect();
        crate::artifact::write(found.join("kept.txt"), &kept).unwrap();
    }
    let front = front_times(&cases);
    let counted: crate::counts::Rows = {
        let c = COUNTS.lock().unwrap();
        (cases.iter())
            .filter_map(|(id, p)| Some((id.clone(), *c.get(p)?)))
            .collect()
    };
    for (name, text) in [
        ("front.tsv", &front),
        ("instances.tsv", &crate::counts::render(&counted)),
        ("times.tsv", &times),
        ("status.tsv", &status::render(&got)),
        (crate::triage::ORIGINS, &origins),
        ("queue.txt", &queue),
        ("id.txt", &crate::ident::line(&cfg().root, cfg().cxx)),
        (crate::health::FLAKY, &flaky_lines()),
    ] {
        crate::artifact::write(found.join(name), text).unwrap();
    }

    let path = root.join(STATUS);
    let listed = status::read(&path);
    let debt = std::fs::read_to_string(root.join("tests/debt.toml")).unwrap_or_default();
    let owed = status::owed(&debt);
    let timeouts = status::excused_timeouts(&debt, &listed, &got);
    let on_disk: std::collections::BTreeSet<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
    let ran: std::collections::BTreeSet<&str> = cases.iter().map(|(id, _)| id.as_str()).collect();
    let front = !cfg().cxx;
    // A row is settled by this run if its case ran (and C++ was built, for a C++ row), or if
    // its case is gone from disk in a run over every case. A front-end run compares no event
    // streams, so it leaves a split row as it is.
    let split = |k: &status::Key| listed.get(k).is_some_and(|r| r.verdict == "split");
    let covers = |k: &status::Key| {
        let gone = only.is_none() && mine(&k.case) && !on_disk.contains(k.case.as_str());
        gone || ran.contains(k.case.as_str()) && !(front && (k.config == "cpp" || split(k)))
    };
    let gone = status::gone(&listed, &got, covers);
    let got: status::Rows = (got.into_iter())
        .filter(|(k, r)| !(front && split(k) && r.verdict == "pass"))
        .collect();
    // CI's sharded run is the full run: every result it finds must be listed, C++ ones too.
    let total = r.shard.is_some();
    let mut off = Vec::new();
    // Write the comparator's decisions beside the shard. Consumers never have
    // to infer a regression from log lines or reimplement the baseline rules.
    let mut changes = String::from("case\tstage\tconfig\tkind\texpected\tactual\tnote\n");
    for (key, row) in &got {
        let held = status::baseline(&listed, key);
        let was = held.map_or("no row", |r| r.verdict.as_str());
        let change = status::compare_in(held, row, total);
        let excused = owed.contains(key) || timeouts.contains(key);
        if total && matches!(change, status::Change::Worse) {
            let kind = if excused {
                "debt"
            } else if held.is_none() {
                "unlisted"
            } else {
                "regression"
            };
            changes += &format!(
                "{}\t{}\t{}\t{kind}\t{was}\t{}\t{}\n",
                key.case, key.stage, key.config, row.verdict, row.note
            );
        }
        match change {
            status::Change::Same => match listed.get(key) {
                Some(l) if l.note != row.note && key.stage == "check" && row.verdict == "pass" => {
                    println!("said: {key}: {} -> {}", l.note, row.note)
                }
                _ => {}
            },
            status::Change::Better => println!("better: {key}: {was} -> {}", row.verdict),
            status::Change::Worse if excused => {
                println!("owed: {key}: {was} -> {} (tests/debt.toml)", row.verdict)
            }
            status::Change::Worse if held.is_none() => off.push(status::unlisted(key, row)),
            status::Change::Worse => {
                off.push(format!("{key}: {was} -> {}: {}", row.verdict, row.note))
            }
        }
    }
    let bless = r.ledger == crate::Ledger::Bless;
    for growth in crate::counts::settle(root, &counted, r.ledger, |c| on_disk.contains(c))? {
        if total {
            changes += &format!(
                "{}\tcounter\tinstances\tregression\t{:?}\t{:?}\t{:?}\n",
                growth.case,
                growth.expected,
                growth.actual,
                crate::counts::NAMES
            );
        }
        off.push(growth.to_string());
    }
    if total {
        crate::artifact::write(found.join("changes.tsv"), changes)
            .map_err(|err| format!("cannot record shard changes: {err}"))?;
    }
    if r.ledger != crate::Ledger::Check {
        let merged = status::merge(&listed, &got, &gone, bless, &owed);
        (gone.iter().filter(|k| !merged.contains_key(*k)))
            .for_each(|key| println!("gone: {key}: its row is dropped"));
        if merged != listed {
            status::write_ledger(&path, &merged)
                .map_err(|err| format!("cannot update {}: {err}", path.display()))?;
        }
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    (status::by_case(&got).values())
        .for_each(|r| *counts.entry(r.verdict.as_str()).or_default() += 1);
    let counts: Vec<String> = counts.iter().map(|(s, n)| format!("{n} {s}")).collect();
    println!("cpl-dev: {} cases: {}", cases.len(), counts.join(", "));
    println!("from: {}", crate::ident::line(&cfg().root, cfg().cxx));
    println!("unbuilt, by cause (all in {}/queue.txt):", found.display());
    queue.lines().take(10).for_each(|l| println!("  {l}"));
    // One row per case that got worse, so a land onto a main already worse is refused for the
    // rows it adds, not let through as "red at the base too" (new_reds.py).
    if cfg().cache {
        let n = |a: &std::sync::atomic::AtomicUsize| a.load(std::sync::atomic::Ordering::Relaxed);
        println!(
            "cache: {} kept, {} ran, {} kept ones rerun and compared; in {}",
            n(&cache::HITS),
            n(&cache::RUNS),
            n(&cache::AUDITED),
            cache::dir().display()
        );
        off.extend(
            (cache::MISMATCHED.lock().unwrap().iter())
                .map(|(c, kept, ran)| format!("cache-mismatch: {c}: kept {kept} but ran {ran}")),
        );
    }
    let mut over = None;
    if !cfg().cxx {
        let (line, is_over) = focused_line(cases.len(), started.elapsed());
        println!("{line}");
        over = (r.focused && is_over).then_some(line);
    }
    off.iter().for_each(|l| println!("{}", finding(l)));
    if let Some(line) = over.filter(|_| off.is_empty() || bless) {
        return Err(format!("{line}: the focused corpus ran past its budget; `cargo xtask health` names its slowest cases"));
    }
    if bless || off.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} rows of {} cases got worse than {STATUS} or {} say, or have no row (`cargo xtask cases --bless`, or CPL_BLESS=1 under the test suites, records them):\n{}",
        off.len(),
        cases.len(),
        crate::counts::INSTANCES,
        off.join("\n")
    ))
}

/// The listed passes this run saw time out on a full machine and pass alone, as `cpl-flaky/1`.
static LOAD_FLAKY: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// This run's `cpl-flaky/1` records: load timeouts, then kept verdicts a rerun disagreed with.
fn flaky_lines() -> String {
    let load = LOAD_FLAKY.lock().unwrap().clone();
    let audit = (cache::MISMATCHED.lock().unwrap().iter())
        .map(|(c, kept, ran)| crate::health::flaky(c, "audit", kept, ran))
        .collect::<Vec<_>>();
    load.into_iter().chain(audit).map(|l| l + "\n").collect()
}

/// `ID<TAB>MS` per case this run's warm workers compiled, slowest first, then `ID<TAB>-` per
/// one whose worker died untimed (check bench.corpus-front).
fn front_times(cases: &[(String, PathBuf)]) -> String {
    let front = FRONT.lock().unwrap();
    let rows: Vec<(Option<u64>, String)> = (cases.iter())
        .filter_map(|(id, p)| Some((*front.get(p)?, id.clone())))
        .collect();
    let text = front::rows(&rows);
    if let Some(f) = front::Front::of(&front::parse(&text)) {
        say(&f.line());
    }
    text
}

/// [`status::without_cxx`] of `tests/status.tsv`.
pub fn without_cxx(root: &Path, ids: &BTreeSet<String>) -> Option<String> {
    status::without_cxx(&status::read(&root.join(STATUS)), ids)
}

/// Exact case ids for a focused conformance or editor run.
pub fn listed_cases() -> Option<BTreeSet<String>> {
    cpl_env::NEXT_CASES.text().map(|f| {
        let ids = std::fs::read_to_string(&f).unwrap_or_else(|e| panic!("CPL_NEXT_CASES={f}: {e}"));
        ids.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect()
    })
}

/// The ids of the case files changed since origin/main: committed, staged, edited or new.
pub fn changed(root: &Path) -> BTreeSet<String> {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    let files = [
        git(&["diff", "--name-only", "origin/main...HEAD"]),
        git(&["diff", "--name-only", "HEAD"]),
        git(&["ls-files", "--others", "--exclude-standard"]),
    ];
    (files.iter().flat_map(|f| f.lines()))
        .filter(|f| f.ends_with(".cp") && root.join(f).is_file())
        .filter_map(|f| match f.strip_prefix("spec/conformance/") {
            Some(id) => Some(id.to_string()),
            None => (f.strip_prefix("crates/cpl-driver/tests/programs/"))
                .filter(|n| !n.contains('/'))
                .map(|n| format!("next/{n}")),
        })
        .collect()
}
