//! Every conformance case under `spec/conformance`, and every program in `tests/programs`
//! (the same header format), against the result its header states. The header comes from
//! the spec, not from what this crate or today's compiler prints.
//!
//! A case that runs is run three ways on its `// input:`: the reference interpreter on the
//! linked instances, the same on canonical IR, and the emitted C++ under ASan and UBSan.
//! All three give the same stdout, exit status and events, within 10 seconds each, or the
//! longer `// timeout:` a case's header gives.
//!
//! Each case's verdict is a row of `tests/status.tsv` at the repository root
//! (`cpl_cases::status`): a run prints only the rows that changed, writes better ones back,
//! and fails on a worse one. Shards only write their results under `target/cpl-driver/`
//! unless explicitly blessed. Background runs always check both ledgers read-only.
//!
//! The runner itself is `cpl_cases::run`; these tests drive it and pin its behaviour.

use cpl_api::dev::{Build, Verdict};
use cpl_api::{Change, FileId, Workspace};
use cpl_cases::run::{self, cfg, cxx, parallel, *};
use cpl_cases::shard::shard_spec;
use cpl_cases::{header_values, parse_header, status, Expect, Ledger};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Names this checkout and the binary under test to the runner: `CPL_HARNESS` when set (a
/// background run's frozen copy, so a rebuild never swaps it mid-run), else the one cargo built
/// beside this test.
fn setup() {
    let bin =
        |var: &str, built: &str| std::env::var_os(var).map_or(PathBuf::from(built), PathBuf::from);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    run::init(run::Config {
        root: root.canonicalize().expect("the checkout's root"),
        bin: bin("CPL_HARNESS", env!("CARGO_BIN_EXE_cpl-harness")),
        cxx: cpl_env::NEXT_CXX.is_set(),
        keep: cpl_env::NEXT_KEEP.is_set(),
        cache: false,
    });
}

/// Every case by id: the conformance suite's and cpl-driver's own, sorted.
fn all_cases() -> Vec<(String, PathBuf)> {
    run::all_cases(&cfg().root)
}

fn ledger(frozen: bool, sharded: bool, bless: bool) -> Ledger {
    // A background compiler can be several revisions old when it finishes.
    // Even an inherited CPL_BLESS must not let it overwrite a newer baseline.
    if frozen || (sharded && !bless) {
        Ledger::Check
    } else {
        Ledger::recording(bless)
    }
}

#[test]
fn replaying_a_shard_checks_the_baseline_without_updating_it() {
    assert_eq!(ledger(false, true, false), Ledger::Check);
    assert_eq!(ledger(false, true, true), Ledger::Bless);
    assert_eq!(ledger(false, false, false), Ledger::Record);
    assert_eq!(ledger(false, false, true), Ledger::Bless);
}

#[test]
fn background_runs_never_record_status_or_instance_counts() {
    for sharded in [false, true] {
        for bless in [false, true] {
            assert_eq!(ledger(true, sharded, bless), Ledger::Check);
        }
    }
}

#[test]
fn every_case_has_its_recorded_status() {
    setup();
    let shard = cpl_env::NEXT_SHARD.text().map(|s| shard_spec(&s));
    let r = run::Record {
        only: cpl_env::NEXT_ONLY.text(),
        listed: run::listed_cases(),
        shard,
        ledger: ledger(
            std::env::var_os("CPL_HARNESS").is_some(),
            shard.is_some(),
            cpl_env::BLESS.is_set(),
        ),
        focused: false,
    };
    if let Err(e) = run::record(&r) {
        panic!("{e}");
    }
}

#[test]
fn a_case_with_companions_records_costs_under_its_original_path() {
    setup();
    let id = "core-01/free-form-call-takes-the-override.cp";
    let path = cfg().root.join("spec/conformance").join(id);
    assert_eq!(verdict(&path).0, "pass");
    let counts = COUNTS.lock().unwrap()[&path];
    assert!(counts[0] > 0);
    // Only fresh compiles contribute to the front-end timing distribution.
    if !cfg().keep {
        assert!(FRONT.lock().unwrap()[&path].is_some());
    }
}

#[test]
fn a_form_killed_at_the_limit_is_a_timeout() {
    setup();
    let ran = |status| Ran {
        status,
        stdout: String::new(),
        stderr: String::new(),
    };
    let limit = Duration::from_secs(10);
    let want = Some(("timeout", "the engine passed 10 s".to_string()));
    assert_eq!(killed("engine", &ran(None), limit), want);
    assert_eq!(killed("engine", &ran(Some(3)), limit), None);
}

/// A bound on a struct whose arguments are still open is checked in time: solving it once
/// read an unknown argument as itself, not the error, and never ended (`bsearch`'s `Cut<_>`,
/// LiChao's `Show`).
#[test]
fn a_bound_on_a_struct_left_open_checks_in_time() {
    setup();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let limit = Duration::from_secs(10);
    let cases = [
        "traits/Show/LiChao--show.cp",
        "core-01/comprehension-if-let-binds-later-clauses.cp",
        "core-01/static-expression-type-argument.cp",
        "core-02/alias-constructs.cp",
        "core-07/bsearch-on-a-coalesced-map-value-is-the-list-one.cp",
        "core-07/bsearch-on-list-is-int.cp",
        "core-07/rev-and-filter-keys-walk.cp",
        "core-08/list-bsearch-never-picks-range-bsearch.cp",
        "core-08/struct-arg-reaches-new-bound-args.cp",
        "std-dp/backtrack-preorder-depths.cp",
        "std-fenwick/sum-over-range-suggests-fold.cp",
        "std-geometry/closest-pair-one-point-traps.cp",
        "std-seq/maximal-window-sum.cp",
        "traits/Show/DisjointSparseTable--show.cp",
        "traits/Show/LinearRmq--show.cp",
        "traits/Show/MergeSortTree--show.cp",
        "traits/Show/Prefix--show.cp",
        "traits/Show/RangeKth--show.cp",
        "traits/Show/RingSlice--show.cp",
        "traits/Show/SparseTable--show.cp",
    ];
    parallel::parallel(&cases, |&case| {
        let path = here.join("../../spec/conformance").join(case);
        let ran = next(&path, &["--check"], &[], limit);
        assert_eq!(killed("check", &ran, limit), None, "{case}");
    });
}

/// A case past the reference interpreter's depth cap has no oracle run: it is `too-deep`, compared
/// engine against C++ alone, and never a pass.
#[test]
fn a_case_past_the_oracles_depth_is_never_a_pass() {
    setup();
    // Loop bodies still use the host walk. Direct calls under an if now
    // resume on explicit frames, including core-13/deep-recursion.
    let path = std::env::temp_dir().join(format!("cpl-depth-{}.cp", std::process::id()));
    std::fs::write(
        &path,
        "// expect: ok, output \"30000\"\nfn depth(n: Int) -> Int:\n    while n > 0:\n        return 1 + depth(n - 1)\n    0\nprint(depth(30000))\n",
    )
    .unwrap();
    let verdict = verdict_within(&path, Some(TOOL_LIMIT));
    std::fs::remove_file(path).unwrap();
    assert_eq!(verdict, ("too-deep", String::new()));
}

/// A case's list follows the depth the oracle reached, not the wall time a run took: a raw run
/// the worker kept stays too deep after its watchdog stops a later form, and a deep case's
/// C++ killed at the limit is still `too-deep` (core-13/deep-recursion went timeout/too-deep
/// across published verdicts by the C++'s time alone).
#[test]
fn a_deep_case_is_judged_by_depth_not_time() {
    setup();
    let dir = std::env::temp_dir().join(format!("cpl-next-deep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in [
        ("timeout", ""),
        ("raw.code", "5"),
        ("raw.out", ""),
        ("raw.err", "too deep\n"),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let path = dir.join("case.cp");
    let none = Ran {
        status: None,
        stdout: String::new(),
        stderr: String::new(),
    };
    let forms = Forms {
        dir: dir.clone(),
        path: &path,
        input: &[],
        limit: LIMIT,
        compiled: Ran {
            status: None,
            stdout: String::new(),
            stderr: String::new(),
        },
    };
    assert_eq!(forms.form("raw", &["--raw"]).status, Some(5));
    assert_eq!(forms.form("engine", &["--engine"]).status, None);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        killed_past(true, "C++", &none, LIMIT),
        Some(("too-deep", String::new()))
    );
    assert_eq!(
        killed_past(false, "C++", &none, LIMIT),
        Some(("timeout", "the C++ passed 10 s".into()))
    );
    let done = Ran {
        status: Some(0),
        ..none
    };
    assert_eq!(killed_past(true, "C++", &done, LIMIT), None);
}

/// A case the reference interpreter runs past its limit still runs on the engine, in a process
/// of its own past the worker's `timeout`, and that run answers to the header alone: a slow
/// case hides no backend that breaks on it.
#[test]
fn a_case_past_the_oracles_limit_still_runs_its_backends() {
    setup();
    let dir = std::env::temp_dir().join(format!("cpl-next-past-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("timeout"), "run").unwrap();
    let path = dir.join("case.cp");
    std::fs::write(&path, "print(1 + 2)\n").unwrap();
    let forms = Forms {
        dir: dir.clone(),
        path: &path,
        input: &[],
        limit: TOOL_LIMIT,
        compiled: Ran {
            status: None,
            stdout: String::new(),
            stderr: String::new(),
        },
    };
    let engine = |expect: Expect| {
        let rows = past_the_oracle(&path, "", &[], &expect, &forms, TOOL_LIMIT);
        let row = rows
            .into_iter()
            .find(|r| r.config == "engine")
            .expect("an engine row");
        (row.verdict, row.detail)
    };
    assert_eq!(
        engine(Expect::OkOutput("3".into())),
        ("pass", String::new())
    );
    assert_eq!(
        engine(Expect::OkOutput("4".into())),
        ("wrong-output", "wanted \"4\", got \"3\\n\"".into())
    );
    let wants_a_rejection = Expect::Exit(1);
    let rows = past_the_oracle(&path, "", &[], &wants_a_rejection, &forms, TOOL_LIMIT);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(rows, Vec::new());
}

#[test]
fn an_exit_1_case_names_its_error() {
    setup();
    let dir = std::env::temp_dir().join(format!("cpl-next-exit1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let case = dir.join("exit1.cp");
    std::fs::write(
        &case,
        "// expect: exit 1\n// tool: check\nlet x: Int = true\n",
    )
    .unwrap();
    let got = verdict(&case);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(got.0, "bad-header", "{}", got.1);
}

#[test]
fn a_misplaced_case_is_one_row_named_by_id_and_kind() {
    setup();
    for (line, row) in [
        (
            "core-01/a.cp: passed, now wrong: wanted ok, got E0302",
            "core-01/a.cp passed, now wrong",
        ),
        (
            "core-01/a.cp: refused beside a coded verdict on the program (check: E0606)",
            "core-01/a.cp refused beside a coded verdict on the program",
        ),
        (
            "m/b.cp: passes: add it to tests/passing.txt",
            "m/b.cp passes",
        ),
    ] {
        assert_eq!(
            finding(line),
            format!("cpl-finding: every_case_has_its_recorded_status {row} +1")
        );
    }
}

/// The suites whose rejections the commit tier guards: their borrow, escape and sequence
/// errors are the ones a checker change most often stops reporting (12be3511f took
/// next_wrong_accepts from 20 to 62 with no commit-tier test failing).
const GUARDED_SUITES: [&str; 4] = ["core-05/", "core-06/", "core-07/", "std-seq/"];

/// The ids of `tests/old-parser-accepts.txt`: ruled forms (decision 13) the old parser still
/// accepts on main, so cpl-driver on main accepts them too until slice 2 parses with its own.
fn old_parser_accepts(here: &Path) -> std::collections::BTreeSet<String> {
    let root = here.parent().and_then(Path::parent).unwrap();
    let text =
        std::fs::read_to_string(root.join("tests/old-parser-accepts.txt")).unwrap_or_default();
    (text.lines())
        .filter_map(|l| l.split('#').next().map(str::trim))
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

/// The commit tier's wrong-accept guard: every `// expect: E…` case of [`GUARDED_SUITES`] that
/// passing.txt lists, bar the old parser's ruled accepts, is checked by cpl-driver's checker alone,
/// nothing run, and none may be accepted. A wrong error is the full run's to judge, as is a case
/// the lists already hold as wrong.
#[test]
fn guarded_rejections_stay_rejected() {
    setup();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let passing = status::passing(&status::read(&here.join("../..").join(STATUS)));
    let accepted = old_parser_accepts(here);
    let cases: Vec<(String, PathBuf)> = all_cases()
        .into_iter()
        .filter(|(id, _)| GUARDED_SUITES.iter().any(|s| id.starts_with(s)))
        .filter(|(id, _)| passing.contains(id) && !accepted.contains(id))
        .filter(|(_, path)| {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            matches!(parse_header(&text), Ok(Expect::Diag { code, .. }) if code.starts_with('E'))
                && header_values(&text, "tool:").is_empty()
        })
        .collect();
    assert!(!cases.is_empty(), "no guarded rejection was found");
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let files: Vec<Change> = (cases.iter())
        .map(|(_, path)| Change::SetText {
            file: FileId::new(&path.to_string_lossy()),
            text: std::fs::read_to_string(path)
                .expect("the case is read")
                .into(),
        })
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let accepted = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (cases, files, next, accepted) = (&cases, &files, &next, &accepted);
            // A workspace per thread over every case: std is checked once a thread, and a case's
            // verdict reads only its own file and std.
            let ours = move || {
                let mut ws = Workspace::disk();
                ws.apply(files.clone());
                let snapshot = ws.snapshot();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((id, path)) = cases.get(i) else {
                        break;
                    };
                    let file = FileId::new(&path.to_string_lossy());
                    if snapshot.verdict(&file, &Build::default()).unwrap() == Verdict::Accepted {
                        accepted.lock().unwrap().push(id.clone());
                    }
                }
            };
            std::thread::Builder::new()
                .stack_size(1 << 30)
                .spawn_scoped(scope, ours)
                .expect("a checker thread starts");
        }
    });
    let mut accepted = accepted.into_inner().unwrap();
    accepted.sort();
    assert!(
        accepted.is_empty(),
        "cpl-driver now accepts {} case(s) that expect an error, of {} guarded: {}",
        accepted.len(),
        cases.len(),
        accepted.join(", ")
    );
}

/// A kept build or run is never returned for other bytes: changed C++ is built again, a
/// kept C++ that differs from the one asked for is rebuilt, and a binary that changed under
/// the same name is run again.
#[test]
fn a_kept_build_or_run_is_never_stale() {
    setup();
    let flags = ["-x", "c++"];
    let say = |word: &str| {
        format!(
            "#include <cstdio>\nint main() {{ std::puts(\"{word}\"); }}\n// {}\n",
            std::process::id()
        )
    };
    let (one, two) = (say("one"), say("two"));
    let built = |cpp: &str| cxx::build(cpp.as_bytes(), &flags).expect("g++ builds it").0;
    let printed = |bin: &Path| run_kept(bin, b"", LIMIT).stdout;
    let first = built(&one);
    assert_eq!(printed(&first), "one\n");
    let second = built(&two);
    assert_ne!(first, second);
    assert_eq!(printed(&second), "two\n");

    std::fs::copy(&second, &first).unwrap();
    assert_eq!(
        printed(&first),
        "two\n",
        "a run kept for other binary bytes"
    );

    std::fs::write(first.with_extension("cpp"), &two).unwrap();
    assert_eq!(built(&one), first);
    assert_eq!(printed(&first), "one\n", "a build kept for other C++");
}

/// A failed build says the same on every run and machine: it names the C++ by its key,
/// not by the temporary file, whose path holds the home directory and a thread id.
#[test]
fn a_failed_build_names_no_temporary_file() {
    setup();
    let cpp = format!("int main() {{ return x; }}\n// {}\n", std::process::id());
    let said = || cxx::build(cpp.as_bytes(), &["-x", "c++"]).unwrap_err();
    let first = said();
    assert_eq!(first, said());
    let home = std::env::var("HOME").unwrap_or_default();
    assert!(!home.is_empty() && !first.contains(&home), "{first}");
}

/// The harness runs cases on every core; a sample run one at a time gives the same verdicts.
/// What a worker left for one case: each file it wrote in the case's directory.
fn worker_files(w: &mut Worker, path: &Path, dir: &Path) -> BTreeMap<String, String> {
    std::fs::create_dir_all(dir).expect("the case directory is made");
    std::fs::write(dir.join("in"), b"").expect("the input is written");
    assert!(
        matches!(w.finished(path, dir), Ended::Done),
        "{} finishes in the worker",
        path.display()
    );
    let files = std::fs::read_dir(dir)
        .expect("the case directory reads")
        .map(|e| e.unwrap().path());
    let mut out: BTreeMap<String, String> = files
        .map(|f| {
            (
                f.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(&f).unwrap_or_default(),
            )
        })
        .collect();
    let _ = std::fs::remove_dir_all(dir);
    for name in run::HOST_TIMING {
        if let Some(ms) = out.remove(*name) {
            assert!(ms.parse::<u64>().is_ok(), "{name} is a count of ms: {ms:?}");
        }
    }
    out
}

/// The first passing case whose header says it runs (`Ok` or `OkOutput`).
fn a_passing_case_that_runs() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let passing = status::passing(&status::read(&here.join("../..").join(STATUS)));
    (all_cases().into_iter())
        .find(|(id, path)| {
            passing.contains(id)
                && std::fs::read_to_string(path).is_ok_and(|src| {
                    matches!(parse_header(&src), Ok(Expect::Ok | Expect::OkOutput(_)))
                })
        })
        .map(|(_, path)| path)
        .expect("a passing case that runs")
}

#[test]
fn the_front_benchmark_compiles_without_running_the_forms() {
    setup();
    let dir = cfg()
        .root
        .join(format!("target/front-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.cp");
    std::fs::write(&path, "// expect: ok\nprint(1)\n").unwrap();
    let mut worker = Worker::with_args(LIMIT, &["--front-only".into()]);
    let files = worker_files(&mut worker, &path, &dir.join("out"));
    assert_eq!(files.keys().collect::<Vec<_>>(), ["in"]);
    drop(worker);

    let mut cases = vec![("run".to_string(), path)];
    for (id, header) in [
        ("cold", "// tool: check"),
        ("long", "// timeout: 20"),
        ("unsupported", "// tool: fmt"),
        ("bad-header", "// <- here"),
        ("companion", "// file: cp.toml \"\""),
    ] {
        let path = dir.join(format!("{id}.cp"));
        std::fs::write(&path, format!("// expect: ok\n{header}\nprint(1)\n")).unwrap();
        cases.push((id.into(), path));
    }
    let rows = run::front::measure(&cases);
    assert_eq!(
        rows.iter().map(|(_, id)| id.as_str()).collect::<Vec<_>>(),
        ["run", "companion"]
    );
    assert!(rows.iter().all(|(ms, _)| ms.is_some()));
    std::fs::remove_dir_all(dir).unwrap();
}

/// A case the worker stops at its limit leaves a `timeout` file, so the harness calls it a
/// timeout rather than rerunning the forms it never wrote and judging them under that load.
#[test]
fn a_case_past_its_limit_is_a_timeout() {
    setup();
    // A rejected case never reaches the limit, so its worker waits for the next case and the
    // wait below never ends (it hung `nextest` at 1257c5c13).
    let path = a_passing_case_that_runs();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("past-limit")
        .join(std::process::id().to_string());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("in"), b"").unwrap();
    let mut w = Worker::keeping(Duration::ZERO, None);
    assert!(!matches!(w.finished(&path, &dir), Ended::Done));
    // The worker's stdout closes when it stops; a worker still answering never does.
    assert!(
        matches!(
            w.done.recv_timeout(Duration::from_secs(60)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        ),
        "the worker never stopped on {}",
        path.display()
    );
    w.child.wait().expect("the worker exits");
    assert!(
        dir.join("timeout").is_file(),
        "no timeout file in {}",
        dir.display()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A run kept under a key comes back for the same code and input with the same files, marked
/// `kept`.
#[test]
fn a_kept_run_gives_what_the_run_gave() {
    setup();
    // A rejected case keeps nothing: only a run is kept (`kept = None` once passing.txt's first
    // row became an E0410 rejection).
    let path = a_passing_case_that_runs();
    let key = format!("test-{}", std::process::id());
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("kept")
        .join(&key);
    let run = |i: usize| {
        worker_files(
            &mut Worker::keeping(TOOL_LIMIT, Some(&key)),
            &path,
            &root.join(i.to_string()),
        )
    };
    let (first, mut second) = (run(0), run(1));
    assert!(!first.contains_key("kept"), "{first:?}");
    assert_eq!(second.remove("kept").as_deref(), Some(""));
    assert_eq!(first, second);
}

/// A case gives the same in a worker that has compiled others before it as in a worker of its
/// own, so nothing one case leaves (a query, a cache, an instance) reaches the next: lane D
/// saw 120 cases fail only inside the `--all` worker.
#[test]
fn a_case_in_the_worker_gives_what_it_gives_alone() {
    setup();
    let cases: Vec<_> = all_cases()
        .into_iter()
        .filter(|(id, _)| id.starts_with("core-07/") || id.starts_with("std-heap/"))
        .step_by(7)
        .take(12)
        .collect();
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("alone")
        .join(std::process::id().to_string());
    let alone: Vec<_> = std::thread::scope(|s| {
        let runs: Vec<_> = (cases.iter().enumerate())
            .map(|(i, (_, path))| {
                let dir = root.join(format!("alone-{i}"));
                s.spawn(move || worker_files(&mut Worker::keeping(TOOL_LIMIT, None), path, &dir))
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let mut shared = Worker::keeping(TOOL_LIMIT, None);
    let mut differ = vec![];
    for (i, ((id, path), alone)) in cases.iter().zip(&alone).enumerate() {
        let inside = worker_files(&mut shared, path, &root.join(format!("shared-{i}")));
        if &inside != alone {
            let names: Vec<_> = (alone.keys().chain(inside.keys()))
                .filter(|k| inside.get(*k) != alone.get(*k))
                .collect();
            differ.push(format!("{id}: {names:?}"));
        }
    }
    assert!(
        differ.is_empty(),
        "cases the worker gives otherwise than alone:\n{}",
        differ.join("\n")
    );
}

#[test]
fn a_parallel_run_gives_what_a_serial_one_does() {
    setup();
    let cases = all_cases();
    let sample: Vec<_> = cases.iter().step_by(cases.len() / 24 + 1).collect();
    let wide = |p: &PathBuf| verdict_within(p, Some(TOOL_LIMIT));
    let parallel = parallel::parallel(&sample, |(_, p)| wide(p));
    let serial: Vec<_> = sample.iter().map(|(_, p)| wide(p)).collect();
    assert_eq!(parallel, serial);
}

/// Every `@fast` fn in std means its CP body; its op is only a faster way to compute it. So
/// each is called on the edge words and on seeded random ones, and the reference interpreter
/// (the body), the engine and the C++ (the op), and the engine and the C++ under `--bodies`
/// all print the same. A `@fast` fn this cannot call is a finding: `fast_unchecked` in the
/// debt ratchet counts them by the same rule.
#[test]
fn fast_ops_agree_with_their_bodies() {
    setup();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (fns, uncovered) = fast_fns(&here.join("../../std"));
    for u in &uncovered {
        println!("cpl-finding: fast_ops_agree_with_their_bodies {u} +1");
    }
    assert!(
        uncovered.is_empty(),
        "@fast fns no input reaches: {uncovered:?}"
    );
    assert!(!fns.is_empty(), "std has no @fast fn: the scan is broken");
    let dir = here.join("../../target/cpl-driver/scratch/fast-ops");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("fast.cp");
    std::fs::write(&path, fast_program(&fns)).unwrap();
    let body = whole(next(&path, &[], b"", TOOL_LIMIT));
    assert_eq!(body.status, Some(0), "{}{}", body.stdout, body.stderr);
    let ints = fns.iter().filter(|f| f.at == "Int").count();
    let lines = body.stdout.lines().count();
    assert_eq!(lines, fns.len() * FAST_WORDS - ints, "one line per call");
    let agree = |what: &str, ran: Ran| {
        assert!(
            ran.status == Some(0) && ran.stdout == body.stdout,
            "{what}: exit {:?}, first line apart: {:?}",
            ran.status,
            (ran.stdout.lines().zip(body.stdout.lines()))
                .enumerate()
                .find(|(_, (a, b))| a != b)
        );
    };
    for bodies in [&[][..], &["--bodies"]] {
        let flags = |f: &'static str| [&[f][..], bodies].concat();
        agree(
            &format!("engine {bodies:?}"),
            whole(next(&path, &flags("--engine"), b"", TOOL_LIMIT)),
        );
        let cpp = whole(next(&path, &flags("--cpp"), b"", TOOL_LIMIT)).stdout;
        let bin = cxx::build(cpp.as_bytes(), &[&CXX_FLAGS[..], &["c++"]].concat())
            .unwrap_or_else(|e| panic!("C++ {bodies:?}: {e}"))
            .0;
        agree(
            &format!("C++ {bodies:?}"),
            whole(run_kept(&bin, b"", TOOL_LIMIT)),
        );
    }
}

/// A named lint is a lint, as an `L` code is; an error or trap code is not
/// (lints/std-declares-idiom-lints).
#[test]
fn a_named_lint_is_a_lint() {
    setup();
    assert!(is_lint("prefix_totals_list") && is_lint("L0101"));
    assert!(!is_lint("E0902") && !is_lint("R0301") && !is_lint("W0101"));
}

/// A case's own `cp.toml`, written by `// file:`, defines its judge; without one only a
/// built-in judge resolves (tools-judge/check-memory-over-the-judges-limit).
#[test]
fn a_case_judge_comes_from_its_own_cp_toml() {
    setup();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = here.join("../../target/cpl-driver/scratch/judge-of-a-case");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let case = dir.join("case.cp");
    std::fs::write(&case, "// expect: exit 1\n// judge: small\nprint(1)\n").unwrap();
    assert_eq!(judge(&case), None, "`small` is no built-in judge");
    std::fs::write(
        dir.join("cp.toml"),
        "[judge.small]\nextends = \"generic\"\nmemory_mb = 1\n",
    )
    .unwrap();
    assert_eq!(judge(&case).as_deref(), Some("small=1"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without `--trace` a trap names the line of the operation that trapped on every runner,
/// also when that operation sits inside a `return`, a condition or a larger expression.
#[test]
fn a_trap_names_its_line_without_trace() {
    setup();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = here.join("../../target/cpl-driver/scratch/trap-lines");
    std::fs::create_dir_all(&dir).unwrap();
    let bodies = [
        (
            "return",
            "    if n > 5:\n        return 0\n    return 10 / n\n",
        ),
        (
            "cond",
            "    if 10 / n > 1:\n        return 1\n    return 2\n",
        ),
        ("nested", "    let k = 3\n    return k + 10 / n\n"),
    ];
    for (name, body) in bodies {
        let path = dir.join(format!("{name}.cp"));
        std::fs::write(&path, format!("fn f(n: Int) -> Int:\n{body}print(f(0))\n")).unwrap();
        let line = body.lines().position(|l| l.contains("10 / n")).unwrap() + 2;
        let want = format!("trap: R0203: line {line}: division by zero");
        let cpp = whole(next(&path, &["--cpp"], b"", TOOL_LIMIT)).stdout;
        let bin = cxx::build(cpp.as_bytes(), &[&CXX_FLAGS[..], &["c++"]].concat())
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .0;
        for (what, ran) in [
            ("reference", whole(next(&path, &[], b"", TOOL_LIMIT))),
            ("engine", whole(next(&path, &["--engine"], b"", TOOL_LIMIT))),
            ("C++", whole(run_kept(&bin, b"", TOOL_LIMIT))),
        ] {
            assert_eq!(trap_line(&ran.stderr), want, "{name} on {what}");
        }
    }
}

#[test]
fn the_cpp_log_names_the_pass_that_projects_a_lent_record() {
    setup();
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/conformance/core-05/read-through-a-lend-copies-no-node.cp");
    let emit = |flags: &[&str]| whole(next(&path, flags, b"", TOOL_LIMIT));
    let plain = emit(&["--release", "--cpp"]);
    let logged = emit(&["--release", "--cpp", "--log", "opt", "--text"]);
    assert_eq!(logged.status, Some(0), "{}", logged.stderr);
    assert_eq!(logged.stdout, plain.stdout);
    assert!(
        logged.stderr.contains("pass=indexed changed=true"),
        "{}",
        logged.stderr
    );
}

/// A traced C++ run writes its whole trace, past its buffer, before a trap's line and at exit.
#[test]
fn a_traced_cpp_run_writes_its_whole_trace() {
    setup();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = here.join("../../target/cpl-driver/scratch/trace-flush");
    std::fs::create_dir_all(&dir).unwrap();
    let ends = [("exits", "0"), ("traps", "10 / n")];
    for (name, end) in ends {
        let path = dir.join(format!("{name}.cp"));
        let src =
            format!("fn f(n: Int) -> Int = if n == 0: {end} else: f(n - 1) + 1\nprint(f(5000))\n");
        std::fs::write(&path, src).unwrap();
        let cpp = whole(next(&path, &["--cpp", "--trace"], b"", TOOL_LIMIT)).stdout;
        let bin = cxx::build(cpp.as_bytes(), &[&CXX_FLAGS[..], &["c++"]].concat())
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .0;
        let (want, got) = (
            whole(next(&path, &["--trace"], b"", TOOL_LIMIT)),
            whole(run_kept(&bin, b"", TOOL_LIMIT)),
        );
        assert!(
            got.stderr.len() > 1 << 16,
            "{name}: the trace fits its buffer"
        );
        assert_eq!(comparable_end(&got), comparable_end(&want), "{name}");
    }
}

/// A trace shows a range by its ends on every runner, alone or as a struct's field, so a traced
/// `0..` never walks its values (Rtrace.8).
#[test]
fn a_trace_shows_a_range_by_its_ends() {
    setup();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = here.join("../../spec/conformance/tools-trace/trace-shows-a-range-by-its-ends.cp");
    let cpp = whole(next(&path, &["--cpp", "--trace"], b"", TOOL_LIMIT)).stdout;
    let bin = cxx::build(cpp.as_bytes(), &[&CXX_FLAGS[..], &["c++"]].concat())
        .unwrap()
        .0;
    for (what, ran) in [
        (
            "reference",
            whole(next(&path, &["--trace"], b"", TOOL_LIMIT)),
        ),
        (
            "engine",
            whole(next(&path, &["--engine", "--trace"], b"", TOOL_LIMIT)),
        ),
        ("C++", whole(run_kept(&bin, b"", TOOL_LIMIT))),
    ] {
        let lines = [
            "ev set r 0..=9223372036854775806",
            "ev set s 2..=8 7",
            "ev enter size 2..=8 7",
        ];
        for want in lines {
            assert!(
                ran.stderr.lines().any(|l| l == want),
                "{what}: no `{want}` in {}",
                ran.stderr
            );
        }
        assert_eq!(ran.stdout, "7 7\n", "{what}");
    }
}

/// Every case `tests/smoke.txt` lists, a sample of unions, closures, lent slots and traced
/// instances, gives traced C++ that g++ accepts: a commit-tier check, quick enough to run on
/// every commit, that the C++ backend still builds what the listed passes cover.
#[test]
fn the_smoke_sample_gives_cpp_gxx_accepts() {
    setup();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ids = std::fs::read_to_string(here.join("tests/smoke.txt")).unwrap();
    let ids: Vec<&str> = (ids.lines().map(str::trim))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let cases: BTreeMap<String, PathBuf> = all_cases().into_iter().collect();
    let dir = here.join("../../target/cpl-driver/scratch/smoke");
    std::fs::create_dir_all(&dir).unwrap();
    let bad = parallel::parallel(&ids, |id| {
        let path = cases
            .get(*id)
            .unwrap_or_else(|| panic!("{id}: no such case"));
        let ran = whole(next(path, &["--cpp", "--trace"], b"", TOOL_LIMIT));
        if ran.status != Some(0) {
            return Some(format!(
                "{id}: not accepted, so not a sample: {}",
                ran.stdout.trim()
            ));
        }
        let cpp = ran.stdout;
        let file = dir.join(format!("{}.cpp", id.replace('/', "_")));
        std::fs::write(&file, cpp).unwrap();
        let out = Command::new("g++")
            .args(["-std=c++17", "-fsyntax-only", "-w"])
            .arg(&file)
            .output()
            .expect("g++ runs");
        let err = String::from_utf8_lossy(&out.stderr);
        let first = err.lines().find(|l| l.contains("error")).unwrap_or("");
        (!out.status.success()).then(|| format!("{id}: {first}"))
    });
    let bad: Vec<String> = bad.into_iter().flatten().collect();
    assert!(bad.is_empty(), "g++ rejects:\n{}", bad.join("\n"));
}

/// How many words each `@fast` fn is called on: the edge words, then seeded random ones.
const FAST_WORDS: usize = 256;

/// The words a `@fast` fn is called on: 0, every power of two and its neighbours, the
/// all-ones word, then random words from a fixed seed.
fn fast_words() -> Vec<u64> {
    let mut w = vec![0, u64::MAX];
    for k in 0..64 {
        let p = 1u64 << k;
        w.extend([p, p - 1, p.wrapping_add(1)]);
    }
    w.sort_unstable();
    w.dedup();
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    while w.len() < FAST_WORDS {
        s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        w.push(z ^ (z >> 31));
    }
    w
}

/// A `@fast` fn of std: its module, its name and the type it is called at.
struct FastFn {
    module: String,
    name: String,
    at: &'static str,
}

/// The types a `@fast` fn's word can be written in: an `Int` as its two's complement.
const FAST_TYPES: [&str; 2] = ["Int", "U64"];

/// Every `@fast` fn under `std`, once per type it is called at, and the ones no input
/// reaches (`path:line name`): a fn of one parameter whose type is `Int`, `U64` or a `W:
/// Word` is called at each; anything else is not.
fn fast_fns(std_dir: &Path) -> (Vec<FastFn>, Vec<String>) {
    let mut files = Vec::new();
    let mut todo = vec![std_dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            match p.extension() {
                _ if p.is_dir() => todo.push(p),
                Some(x) if x == "cp" => files.push(p),
                _ => {}
            }
        }
    }
    files.sort();
    let src: Vec<(PathBuf, String)> = (files.into_iter())
        .map(|p| (std::fs::read_to_string(&p).unwrap(), p))
        .map(|(s, p)| (p, s))
        .collect();
    let words: Vec<&str> = (src.iter())
        .flat_map(|(_, s)| s.lines())
        .filter_map(|l| l.strip_prefix("impl Word for ")?.strip_suffix(':'))
        .collect();
    let (mut fns, mut uncovered) = (Vec::new(), Vec::new());
    for (p, s) in &src {
        let rel = p.strip_prefix(std_dir).unwrap().with_extension("");
        let module = format!("std.{}", rel.to_string_lossy().replace('/', "."));
        let lines: Vec<&str> = s.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if !l.starts_with("@fast(") {
                continue;
            }
            let Some(sig) = lines[i..].iter().find_map(|l| l.strip_prefix("pub fn ")) else {
                uncovered.push(format!("{}:{} no fn", p.display(), i + 1));
                continue;
            };
            let name = sig.split(['<', '(']).next().unwrap_or(sig).to_string();
            let generic = (sig.split_once('<').filter(|(n, _)| !n.contains('(')))
                .and_then(|(_, g)| g.split_once('>'))
                .and_then(|(g, _)| g.strip_suffix(": Word"));
            let param = (sig.split_once('(').and_then(|(_, r)| r.split_once(')')))
                .and_then(|(ps, _)| ps.split_once(": "))
                .map(|(_, t)| t)
                .filter(|t| !t.contains(','));
            let at: Vec<&str> = match param {
                Some(t) if Some(t) == generic => words.clone(),
                Some(t) => vec![t],
                None => vec![],
            };
            let known: Vec<&'static str> = (at.iter())
                .filter_map(|t| FAST_TYPES.iter().find(|k| *k == t).copied())
                .collect();
            if at.is_empty() || known.len() < at.len() {
                uncovered.push(format!("{}:{} {name}", p.display(), i + 1));
                continue;
            }
            for at in known {
                fns.push(FastFn {
                    module: module.clone(),
                    name: name.clone(),
                    at,
                });
            }
        }
    }
    (fns, uncovered)
}

/// A program that calls each `@fast` fn on every [`fast_words`] word and prints the results.
fn fast_program(fns: &[FastFn]) -> String {
    let words = fast_words();
    let int = |w: u64| (w as i64).to_string();
    let u64 = |w: u64| format!("(U64({}) << 32) | U64({})", w >> 32, w & 0xffff_ffff);
    // `Int` has no value for the word `1 << 63`, which is `?Int`'s `None` (decision 49).
    let list = |f: &dyn Fn(u64) -> String, int: bool| {
        let xs: Vec<String> = (words.iter())
            .filter(|&&w| !int || w != 1 << 63)
            .map(|&w| f(w))
            .collect();
        format!("[{}]", xs.join(", "))
    };
    let mut p = String::new();
    for f in fns {
        p += &format!("use {}.{{{}}}\n", f.module, f.name);
    }
    p += &format!("let ints = {}\n", list(&int, true));
    p += &format!("let words = {}\n", list(&u64, false));
    for f in fns {
        let xs = if f.at == "Int" { "ints" } else { "words" };
        p += &format!("for x in {xs}: print({}(x))\n", f.name);
    }
    p
}

/// Each *(next)* code of spec/diagnostics.md, which only cpl-driver emits, has a registry trigger
/// that reports exactly it here and a fix that clears it; cpl-cli's catalogue test holds old
/// cpl's codes to the same.
#[test]
fn next_codes_have_an_exact_trigger_and_a_clean_fix() {
    setup();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let table = std::fs::read_to_string(here.join("../../spec/diagnostics.md")).unwrap();
    let codes: Vec<&str> = (table.lines())
        .filter_map(|l| {
            let cells: Vec<&str> = l.split('|').map(str::trim).collect();
            (cells.get(2)?.contains("*(next)*")).then(|| cells[1])
        })
        .collect();
    assert!(!codes.is_empty(), "no *(next)* code: the scan is broken");
    let dir = here.join("../../target/cpl-driver/scratch/next-codes");
    std::fs::create_dir_all(&dir).unwrap();
    let reported = |name: &str, src: &str, input: &str| -> Vec<String> {
        let path = dir.join(format!("{name}.cp"));
        std::fs::write(&path, src).unwrap();
        let ran = whole(next(&path, &[], input.as_bytes(), TOOL_LIMIT));
        (ran.stdout.lines().chain(ran.stderr.lines()))
            .filter_map(|l| {
                l.split(": ").find(|w| {
                    w.len() == 5
                        && w.starts_with(['E', 'W'])
                        && w[1..].bytes().all(|b| b.is_ascii_digit())
                })
            })
            .map(str::to_string)
            .collect()
    };
    let mut failures = Vec::new();
    for code in codes {
        let Some(info) = cpl_diag::registry::lookup(code) else {
            failures.push(format!("{code}: no registry entry"));
            continue;
        };
        let errors = reported(&format!("{code}_trigger"), info.trigger, info.input);
        if errors != [code] {
            failures.push(format!("{code}: trigger reports {errors:?}"));
            continue;
        }
        let errors = reported(&format!("{code}_fix"), info.fix, info.input);
        if !errors.is_empty() {
            failures.push(format!("{code}: fix still reports {errors:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
