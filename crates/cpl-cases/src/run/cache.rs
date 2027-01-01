//! Kept verdicts (plan/next/design/signals.md, "Caches"): a case's rows, reused while nothing
//! they depend on changed. The key is the build its rows depend on (sources, toolchain, profile,
//! g++ for a C++ run, and the `CPL_*` variables that can change a verdict), the run's config, and
//! the case's path and text; the text holds every `// file:` it reads too, and two cases with the
//! same text still get their own rows. A row that depends on the machine's
//! load (a timeout) is never kept. A deterministic slice of hits, a different one each build,
//! is run again and must agree, so a key narrower than what the rows read shows up as
//! `cache-mismatch` instead of hiding a regression. `cpl-cases --fresh` runs every case,
//! and keeps what it ran. A case the front end rejects is kept under a build without the
//! crates past it ([`PAST_FRONT`]), so an optimizer or backend edit keeps its verdict.
use super::judge::Said;
use super::worker::{COUNTS, ERROR_TYPED};
use super::{cfg, fnv};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};

const SCHEMA: &str = "cpl-verdict/2";
/// One hit in this many is run again and compared.
const AUDIT: u64 = 32;
/// The most verdict folders `target/runs/` keeps (a build's own and its front-end one); older
/// ones are deleted, newest kept.
const BUILDS: usize = 16;
/// The crates only a `--cxx` run's rows read: a front-end run's key leaves them out, so an
/// edit to the C++ emitter keeps every front-end verdict.
const CXX_ONLY: [&str; 1] = ["cpl-cpp"];
/// The crates a compile reaches only once the front end accepts: `compile` returns the front
/// end's and link's diagnostics before it optimizes, and nothing runs a rejected program.
const PAST_FRONT: [&str; 4] = ["cpl-opt", "cpl-engine", "cpl-interp", "cpl-cpp"];
/// Where the IR verifier, which checks optimized IR too, says what it found.
const VERIFIER: &str = "crates/cpl-ir/";

pub static HITS: AtomicUsize = AtomicUsize::new(0);
pub static RUNS: AtomicUsize = AtomicUsize::new(0);
pub static AUDITED: AtomicUsize = AtomicUsize::new(0);
/// Each case whose rerun disagreed with its kept verdicts: its path, the kept ones, the new ones.
pub static MISMATCHED: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());

/// The build this run's rows depend on: the harness's sources and std, without [`CXX_ONLY`]
/// unless the run builds C++, and the runner's own sources, since they judge the rows.
pub fn build() -> &'static str {
    static BUILD: LazyLock<String> = LazyLock::new(|| {
        let skip: &[&str] = if cfg().cxx { &[] } else { &CXX_ONLY };
        id_without(skip)
    });
    &BUILD
}

/// [`build`] without [`PAST_FRONT`]: what a front-end rejection's rows depend on.
fn front_build() -> &'static str {
    static BUILD: LazyLock<String> = LazyLock::new(|| id_without(&PAST_FRONT));
    &BUILD
}

fn id_without(skip: &[&str]) -> String {
    let compiler = crate::tree::of_without(&cfg().root, crate::HARNESS, skip);
    let runner = crate::tree::of_without(&cfg().root, "cpl-cases", &[]);
    let machine = machine();
    format!(
        "{:016x}",
        fnv(format!("{compiler}{runner}{machine}").as_bytes())
    )
}

/// The `CPL_*` variables that only pick which cases run, or where a cache or report lives; every
/// other one set is in the key, so a new variable can split the cache but never stale it.
const NOT_VERDICT: [cpl_env::Var; 9] = [
    cpl_env::NEXT_ONLY,
    cpl_env::NEXT_CASES,
    cpl_env::NEXT_SHARD,
    cpl_env::NEXT_KEEP,
    cpl_env::NEXT_CXX,
    cpl_env::CXX_CACHE_DIR,
    cpl_env::CACHE,
    cpl_env::CRASH_DIR,
    cpl_env::BLESS,
];

/// What rows depend on besides sources: the rustc that builds the harness, the harness's profile
/// (its folder under `target/`), g++ when the run builds C++, and the variables [`env_key`] keeps.
fn machine() -> String {
    let rustc = std::process::Command::new("rustc")
        .arg("-V")
        .current_dir(&cfg().root)
        .output()
        .map(|o| o.stdout)
        .unwrap_or_default();
    let profile = cfg().bin.parent().and_then(Path::file_name);
    let gxx: &[u8] = if cfg().cxx {
        super::cxx::gxx_version()
    } else {
        &[]
    };
    let vars = cpl_env::ALL
        .iter()
        .filter_map(|v| Some((v.name(), v.text()?)));
    format!(
        "{}|{profile:?}|{}|{}",
        String::from_utf8_lossy(&rustc).trim(),
        String::from_utf8_lossy(gxx).lines().next().unwrap_or(""),
        env_key(vars)
    )
}

/// `name=value;` for each set variable that can change a verdict, in the order given.
fn env_key<'a>(vars: impl Iterator<Item = (&'a str, String)>) -> String {
    let skip = |n: &str| NOT_VERDICT.iter().any(|v| v.name() == n);
    (vars.filter(|(n, _)| !skip(n)))
        .map(|(n, v)| format!("{n}={v};"))
        .collect()
}

fn config() -> &'static str {
    if cfg().cxx {
        "cxx"
    } else {
        "front"
    }
}

/// Where this run's verdicts are kept: `target/runs/<build>-<config>/`.
pub fn dir() -> PathBuf {
    (cfg().root).join(format!("target/runs/{}-{}", build(), config()))
}

/// Where front-end rejections' verdicts are kept: `target/runs/<front build>-<config>-rejected/`.
fn rejected_dir() -> PathBuf {
    (cfg().root).join(format!(
        "target/runs/{}-{}-rejected",
        front_build(),
        config()
    ))
}

/// Whether `rows` are a rejection the front end or link made, which reads no crate in
/// [`PAST_FRONT`]: check rows only, the first diagnostic made by a compiler line before them.
fn front_rejected(rows: &[Said]) -> bool {
    let past = |o: &str| {
        PAST_FRONT
            .iter()
            .any(|c| o.starts_with(&format!("crates/{c}/")))
    };
    (rows.iter()).all(|r| r.stage == "check")
        && (rows.iter())
            .all(|r| !r.origin.is_empty() && !r.origin.starts_with(VERIFIER) && !past(&r.origin))
}

/// `case`'s rows: kept ones when the key matches, else `run`'s, kept for next time.
pub fn rows(case: &Path, run: impl Fn() -> Vec<Said>) -> Vec<Said> {
    static PRUNE: std::sync::Once = std::sync::Once::new();
    PRUNE.call_once(|| prune(&[dir(), rejected_dir()]));
    let text = std::fs::read(case).unwrap_or_default();
    let (key, typed) = (key(case, &text), fnv(&text));
    let file = dir().join(format!("{key:016x}"));
    let rejected = rejected_dir().join(format!("{key:016x}"));
    let at = |f: &Path| std::fs::read_to_string(f).ok().and_then(|t| read(&t));
    // `--fresh` reads nothing kept but still keeps what it ran, so the next run is quick.
    let kept = (cfg().cache)
        .then(|| at(&rejected).or_else(|| at(&file)))
        .flatten();
    let Some(kept) = kept else {
        RUNS.fetch_add(1, Relaxed);
        let rows = run();
        let to = if front_rejected(&rows) {
            &rejected
        } else {
            &file
        };
        keep(to, case, typed, &rows);
        return rows;
    };
    HITS.fetch_add(1, Relaxed);
    if fnv(format!("{key:016x}{}", build()).as_bytes()).is_multiple_of(AUDIT) {
        AUDITED.fetch_add(1, Relaxed);
        let fresh = run();
        if fresh != kept.rows {
            let shown = |r: &[Said]| r.iter().map(|s| s.verdict).collect::<Vec<_>>().join(",");
            let at = case.strip_prefix(&cfg().root).unwrap_or(case);
            MISMATCHED.lock().unwrap().push((
                at.display().to_string(),
                shown(&kept.rows),
                shown(&fresh),
            ));
        }
        return fresh;
    }
    if kept.typed {
        ERROR_TYPED.lock().unwrap().insert(typed);
    }
    if let Some(c) = kept.counts {
        COUNTS.lock().unwrap().insert(case.to_path_buf(), c);
    }
    kept.rows
}

/// The case's path under the repo root, then its bytes.
fn key(case: &Path, text: &[u8]) -> u64 {
    let rel = case.strip_prefix(&cfg().root).unwrap_or(case);
    let mut bytes = rel.to_string_lossy().into_owned().into_bytes();
    bytes.push(0);
    bytes.extend(text);
    fnv(&bytes)
}

/// Deletes all but the [`BUILDS`] newest verdict folders beside `own`'s, never one of `own`.
fn prune(own: &[PathBuf]) {
    let Some(Ok(entries)) = own[0].parent().map(std::fs::read_dir) else {
        return;
    };
    let mut old: Vec<(std::time::SystemTime, PathBuf)> = (entries.flatten())
        .filter(|e| !own.contains(&e.path()) && e.path().is_dir())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    old.sort();
    let extra = (old.len() + own.len()).saturating_sub(BUILDS);
    for (_, path) in old.into_iter().take(extra) {
        let _ = std::fs::remove_dir_all(path);
    }
}

struct Kept {
    rows: Vec<Said>,
    typed: bool,
    counts: Option<crate::counts::Counts>,
}

fn keep(file: &Path, case: &Path, text_key: u64, rows: &[Said]) {
    if rows.iter().any(|r| r.verdict == "timeout") {
        return;
    }
    let typed = ERROR_TYPED.lock().unwrap().contains(&text_key);
    let mut out = format!("{SCHEMA}\ntyped\t{}\n", u8::from(typed));
    if let Some(c) = COUNTS.lock().unwrap().get(case) {
        out += &format!("counts\t{}\t{}\t{}\n", c[0], c[1], c[2]);
    }
    for r in rows {
        let d = (r.detail.replace('\\', "\\\\").replace('\n', "\\n")).replace('\t', "\\t");
        let (stage, config, verdict, origin) = (r.stage, r.config, r.verdict, &r.origin);
        out += &format!("row\t{stage}\t{config}\t{verdict}\t{origin}\t{d}\n");
    }
    let _ = std::fs::create_dir_all(file.parent().unwrap());
    let _ = crate::artifact::write(file, out);
}

fn read(text: &str) -> Option<Kept> {
    let mut lines = text.lines();
    (lines.next()? == SCHEMA).then_some(())?;
    let mut kept = Kept {
        rows: Vec::new(),
        typed: false,
        counts: None,
    };
    for line in lines {
        let cells: Vec<&str> = line.splitn(6, '\t').collect();
        match cells[..] {
            ["typed", t] => kept.typed = t == "1",
            ["counts", ..] => {
                let n: Vec<u64> = cells[1..].iter().filter_map(|c| c.parse().ok()).collect();
                kept.counts = Some(n.try_into().ok()?);
            }
            ["row", stage, config, verdict, origin, detail] => kept.rows.push(Said {
                stage: intern(stage),
                config: intern(config),
                verdict: intern(verdict),
                detail: unescape(detail),
                origin: origin.to_string(),
            }),
            _ => return None,
        }
    }
    (!kept.rows.is_empty()).then_some(kept)
}

fn unescape(d: &str) -> String {
    let mut out = String::with_capacity(d.len());
    let mut chars = d.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(o) => out.push(o),
                None => {}
            },
            _ => out.push(c),
        }
    }
    out
}

/// A kept row's stage, config or verdict as the `&'static str` a [`Said`] holds: each distinct
/// word is leaked once, and there are a few dozen.
fn intern(word: &str) -> &'static str {
    static WORDS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut words = WORDS.lock().unwrap();
    if let Some(w) = words.get(word) {
        return w;
    }
    let w: &'static str = Box::leak(word.to_string().into_boxed_str());
    words.insert(w);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_that_can_change_a_verdict_is_in_the_key_and_a_case_picker_is_not() {
        let vars = [
            ("CPL_NEXT_ONLY", "core-01".to_string()),
            ("CPL_STD_DIR", "/tmp/std".to_string()),
            ("CPL_CONFORM_CXXFLAGS", "-O0".to_string()),
        ];
        assert_eq!(
            env_key(vars.into_iter()),
            "CPL_STD_DIR=/tmp/std;CPL_CONFORM_CXXFLAGS=-O0;"
        );
    }

    #[test]
    fn a_kept_verdict_reads_back_as_written() {
        let said = |v: &'static str, d: &str| Said {
            stage: "run",
            config: "next",
            verdict: v,
            detail: d.into(),
            origin: "crates/x/src/y.rs:3".into(),
        };
        let rows = vec![said("pass", ""), said("wrong-output", "a\tb\nc \\n")];
        let dir = std::env::temp_dir().join(format!("cpl-verdict-{}", std::process::id()));
        let file = dir.join("k");
        std::fs::create_dir_all(&dir).unwrap();
        keep(&file, Path::new("nowhere.cp"), 7, &rows);
        let kept = read(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!((kept.rows, kept.typed, kept.counts), (rows, false, None));
        let case = dir.join("user.cp");
        COUNTS.lock().unwrap().insert(case.clone(), [8, 2, 8]);
        keep(&file, &case, 7, &[said("pass", "")]);
        COUNTS.lock().unwrap().remove(&case);
        let kept = read(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(kept.counts, Some([8, 2, 8]));
        keep(&file, Path::new("nowhere.cp"), 7, &[said("timeout", "")]);
        let still = read(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(still.rows[0].verdict, "pass", "a timeout is never kept");
        assert!(read("cpl-verdict/0\nrow\trun\tnext\tpass\t\n").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_a_rejection_made_before_the_optimizer_is_kept_past_its_edits() {
        let row = |stage: &'static str, origin: &str| Said {
            stage,
            config: "next",
            verdict: "pass",
            detail: String::new(),
            origin: origin.into(),
        };
        let check = "crates/cpl-check/src/expr.rs:95";
        assert!(front_rejected(&[row("check", check)]));
        assert!(front_rejected(&[row(
            "check",
            "crates/cpl-own/src/check.rs:9"
        )]));
        assert!(
            !front_rejected(&[row("check", check), row("run", "")]),
            "it ran"
        );
        assert!(
            !front_rejected(&[row("check", "")]),
            "accepted, or never compiled"
        );
        let verify = "crates/cpl-ir/src/verify.rs:225";
        assert!(
            !front_rejected(&[row("check", verify)]),
            "the verifier reads optimized IR"
        );
        assert!(!front_rejected(&[row(
            "check",
            "crates/cpl-opt/src/lib.rs:3"
        )]));
    }
}
