//! `cargo xtask fuzz`: programs nobody wrote, run on every backend and compared (signals.fuzz).
//!
//! Each seed's program from [`gen`] is valid by construction: it checks, never traps and reads no
//! input. So the reference interpreter, the engine and (with `--cxx`) the C++ must each run it to
//! exit 0 and print the same bytes; anything else is a finding. A finding's program stays under
//! `target/fuzz/` so it replays alone, and the same seed always gives the same program.
pub mod gen;

use crate::run::{run_within, Ran};
use crate::triage::quote;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What went wrong with one seed's program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub seed: u64,
    /// `rejected`, `trap`, `refused`, `crash`, `timeout`, `no-cxx` or `mismatch`.
    pub kind: &'static str,
    /// The backend it happened on: `interp`, `engine` or `cpp`.
    pub on: &'static str,
    pub detail: String,
}

/// The first finding in one program's runs, the reference interpreter's first: a run that was
/// rejected (exit 1), trapped (3), refused as unbuilt (4) or crashed (any other exit), ran past
/// the limit, or printed other than the first.
pub fn judge(seed: u64, runs: &[(&'static str, Ran)]) -> Option<Finding> {
    let found = |kind, on, detail: String| {
        Some(Finding {
            seed,
            kind,
            on,
            detail,
        })
    };
    let first_line = |s: &str| s.lines().next().unwrap_or("").chars().take(200).collect();
    for (on, r) in runs {
        match r.status {
            None => return found("timeout", on, String::new()),
            Some(0) => {}
            Some(1) => return found("rejected", on, first_line(&r.stderr)),
            Some(3) => return found("trap", on, first_line(&r.stderr)),
            Some(4) => return found("refused", on, first_line(&r.stderr)),
            Some(c) => return found("crash", on, format!("exit {c}: {}", first_line(&r.stderr))),
        }
    }
    let (_, want) = runs.first()?;
    for (on, r) in &runs[1..] {
        let (w, g) = (want.stdout.lines(), r.stdout.lines());
        if let Some((i, (w, g))) = w.zip(g).enumerate().find(|(_, (w, g))| w != g) {
            return found(
                "mismatch",
                on,
                format!("line {}: interp {w:?}, {on} {g:?}", i + 1),
            );
        }
        let (nw, ng) = (want.stdout.lines().count(), r.stdout.lines().count());
        if nw != ng {
            return found(
                "mismatch",
                on,
                format!("interp printed {nw} lines, {on} {ng}"),
            );
        }
    }
    None
}

/// Where and how a fuzz run runs its programs.
pub struct Cfg {
    /// A `cpl-harness`: `FILE --raw` is the reference interpreter, `FILE` the engine, `FILE
    /// --cpp` the C++.
    pub bin: PathBuf,
    /// Where each program is written; a finding's stays.
    pub dir: PathBuf,
    pub cxx: bool,
    pub limit: Duration,
    /// No seed starts after this, so a run fits its job's time and still reports what it checked.
    pub until: Option<Instant>,
}

/// The program of `seed` run on every backend, and its finding.
pub fn one(cfg: &Cfg, seed: u64) -> Option<Finding> {
    let file = cfg.dir.join(format!("{seed}.cp"));
    crate::artifact::write(&file, gen::program(seed)).expect("the fuzz dir is writable");
    let run = |flags: &[&str]| {
        let mut cmd = Command::new(&cfg.bin);
        cmd.arg(&file).args(flags);
        run_within(cmd, b"", cfg.limit)
    };
    let mut runs = vec![("interp", run(&["--raw"])), ("engine", run(&[]))];
    if cfg.cxx {
        let cpp = run(&["--cpp"]);
        if cpp.status == Some(0) {
            let flags = [&crate::run::CXX_FLAGS[..], &["c++"]].concat();
            match crate::run::cxx::build(cpp.stdout.as_bytes(), &flags) {
                Ok((exe, _)) => runs.push(("cpp", run_within(Command::new(exe), b"", cfg.limit))),
                Err(e) => {
                    let detail = e.lines().next().unwrap_or("").to_string();
                    return Some(Finding {
                        seed,
                        kind: "no-cxx",
                        on: "cpp",
                        detail,
                    });
                }
            }
        } else {
            runs.push(("cpp", cpp));
        }
    }
    let found = judge(seed, &runs);
    if found.is_none() {
        let _ = std::fs::remove_file(&file);
    }
    found
}

/// Every seed in `seeds` on all threads; the findings by seed.
/// The findings of the seeds run, and how many ran: a prefix of `seeds`, all of it unless
/// `cfg.until` passed first.
pub fn run(cfg: &Cfg, seeds: std::ops::Range<u64>) -> (Vec<Finding>, u64) {
    let next = AtomicU64::new(seeds.start);
    let found = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                if cfg.until.is_some_and(|u| Instant::now() >= u) {
                    break;
                }
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed >= seeds.end {
                    break;
                }
                if let Some(f) = one(cfg, seed) {
                    found.lock().unwrap().push(f);
                }
            });
        }
    });
    let mut out = found.into_inner().unwrap();
    out.sort_by_key(|f| f.seed);
    let ran = next.into_inner().min(seeds.end) - seeds.start;
    (out, ran)
}

/// The command that shrinks a finding's program to what still shows it: a disagreement keeps
/// both backends running and printing differently; a timeout or a missing C++ replays its seed.
fn next(f: &Finding, file: &str) -> String {
    let key = f
        .detail
        .split(": ")
        .find(|w| w.starts_with('E') && w.len() == 5);
    match (f.kind, key) {
        ("mismatch", _) => format!("cargo xtask reduce {file} --differ {}", f.on),
        ("timeout" | "no-cxx", _) | (_, None) => {
            format!("cargo xtask fuzz --seed {} --count 1", f.seed)
        }
        (_, Some(code)) => format!("cargo xtask reduce {file} --has {code} --on {}", f.on),
    }
}

/// JSON lines: `id`, one `cpl-fuzz/1` per finding up to `limit`, then `cpl-end/1`.
/// `seeds` of the `asked` from `start` ran; a short run's end names the command for the rest.
pub fn report(
    id: &str,
    dir: &Path,
    found: &[Finding],
    (start, seeds, asked): (u64, u64, u64),
    limit: usize,
) -> Vec<String> {
    let mut out = vec![id.to_string()];
    for f in found.iter().take(limit) {
        let file = dir.join(format!("{}.cp", f.seed)).display().to_string();
        out.push(format!(
            "{{\"schema\":\"cpl-fuzz/1\",\"seed\":{},\"kind\":{},\"on\":{},\"detail\":{},\"file\":{},\"next\":{}}}",
            f.seed,
            quote(f.kind),
            quote(f.on),
            quote(&f.detail),
            quote(&file),
            quote(&next(f, &file))
        ));
    }
    let shown = found.len().min(limit);
    let rest = (seeds < asked).then(|| {
        let more = format!(
            "cargo xtask fuzz --seed {} --count {}",
            start + seeds,
            asked - seeds
        );
        format!(",\"next\":{}", quote(&more))
    });
    out.push(format!(
        "{{\"schema\":\"cpl-end/1\",\"records\":{shown},\"seeds\":{seeds},\"asked\":{asked},\"findings\":{},\"dropped\":{}{}}}",
        found.len(),
        found.len() - shown,
        rest.unwrap_or_default()
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ran(status: Option<i32>, stdout: &str) -> Ran {
        Ran {
            status,
            stdout: stdout.into(),
            stderr: "boom\nmore".into(),
        }
    }

    #[test]
    fn a_seed_gives_the_same_program_every_time() {
        assert_eq!(gen::program(7), gen::program(7));
        assert_ne!(gen::program(7), gen::program(8));
    }

    #[test]
    fn a_planted_backend_disagreement_is_found() {
        let runs = [
            ("interp", ran(Some(0), "1\n2\n")),
            ("engine", ran(Some(0), "1\n3\n")),
        ];
        let f = judge(5, &runs).expect("a finding");
        assert_eq!((f.kind, f.on), ("mismatch", "engine"));
        assert_eq!(f.detail, "line 2: interp \"2\", engine \"3\"");
        assert_eq!(next(&f, "5.cp"), "cargo xtask reduce 5.cp --differ engine");
        let short = [
            ("interp", ran(Some(0), "1\n2\n")),
            ("cpp", ran(Some(0), "1\n")),
        ];
        assert_eq!(
            judge(5, &short).unwrap().detail,
            "interp printed 2 lines, cpp 1"
        );
    }

    #[test]
    fn a_refusal_trap_or_timeout_names_its_backend() {
        let kind = |r: Ran| {
            let f = judge(1, &[("interp", ran(Some(0), "")), ("engine", r)]).unwrap();
            (f.kind, f.on, f.detail)
        };
        assert_eq!(
            kind(ran(Some(1), "")),
            ("rejected", "engine", "boom".into())
        );
        assert_eq!(kind(ran(Some(3), "")), ("trap", "engine", "boom".into()));
        assert_eq!(kind(ran(Some(4), "")), ("refused", "engine", "boom".into()));
        assert_eq!(
            kind(ran(Some(101), "")),
            ("crash", "engine", "exit 101: boom".into())
        );
        assert_eq!(kind(ran(None, "")), ("timeout", "engine", String::new()));
        assert_eq!(
            judge(
                1,
                &[("interp", ran(Some(0), "x")), ("engine", ran(Some(0), "x"))]
            ),
            None
        );
    }

    #[test]
    fn the_report_is_bounded_and_ends_with_its_counts() {
        let f = |seed| Finding {
            seed,
            kind: "trap",
            on: "cpp",
            detail: String::new(),
        };
        let out = report(
            "{\"schema\":\"cpl-id/1\"}",
            Path::new("t"),
            &[f(1), f(2), f(3)],
            (0, 9, 9),
            2,
        );
        assert_eq!(out.len(), 4);
        assert!(out[1].contains("\"next\":\"cargo xtask fuzz --seed 1 --count 1\""));
        let typed = Finding {
            seed: 4,
            kind: "rejected",
            on: "interp",
            detail: "check: program:1:2: E0606: no".into(),
        };
        assert_eq!(
            next(&typed, "t/4.cp"),
            "cargo xtask reduce t/4.cp --has E0606 --on interp"
        );
        assert!(out[3].ends_with("\"seeds\":9,\"asked\":9,\"findings\":3,\"dropped\":1}"));
        let short = report("{}", Path::new("t"), &[], (5, 3, 10), 2);
        assert!(short[1].ends_with(",\"next\":\"cargo xtask fuzz --seed 8 --count 7\"}"));
    }

    #[test]
    fn a_run_past_its_time_starts_no_seed_and_says_so() {
        let cfg = Cfg {
            bin: "no-such-harness".into(),
            dir: "t".into(),
            cxx: false,
            limit: Duration::from_secs(1),
            until: Some(Instant::now()),
        };
        assert_eq!(run(&cfg, 3..9), (Vec::new(), 0));
    }
}
