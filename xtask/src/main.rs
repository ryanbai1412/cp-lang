//! `cargo xtask`: the repository's checks and dev loop (handbook/design/v2/08, 09).
mod allow;
mod arch;
mod artifact;
mod bench;
mod bisect;
mod cases;
mod check;
mod checkstate;
mod ciwall;
mod codecov;
mod coercions;
mod contracts;
mod coverage;
mod debt;
mod derived;
mod doccmds;
mod evidence;
mod exit;
mod forms;
mod front;
mod full;
mod fuzz;
mod gap;
mod land;
mod links;
mod loopbench;
mod metrics;
mod perfdiff;
mod prof;
mod req;
mod rules;
mod runbin;
mod sameir;
mod signals;
mod skill;
mod suites;
mod surface;
mod swallowed;
mod traced;
mod warmcheck;
mod why;
mod work;
mod ws;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask <command>
  arch [--base REV] [--fix] [--seed]   static architecture checks against arch-allow.toml
  arch --near | --staged               what is within a tenth of its size cap | check the index
  check [--wall]                       the local fast gate: arch --fix, rustfmt, affected tests;
                                       --wall times its worst warm case against the 60 s budget
  cases [--changed|--focused|--unbuilt] [--cxx] [--check|--bless] [PART..]
                                       the conformance cases whose ids hold a PART, or the
                                       changed ones, into tests/status.tsv (C++ only with --cxx)
                                       --check compares without updating either tracked ledger
                                       --unbuilt selects recorded unbuilt front-end cases
  cases --diff [--all] [--limit N]     the last run's worse rows grouped by cause (--causes lists them)
  health [--limit N]                   the last case run's cases near their time limit and cases
                                       whose verdict moved within one build, as JSON lines
  coverage [--crate C] [--limit N] [--all|CASE ARGS..]
                                       compiler fns no case reaches, per crate, as JSON lines: the
                                       cases (--focused unless given) on an instrumented build
  diags [--limit N]                    each diagnostic code's pinned error cases, codes no case pins
                                       first, as JSON lines
  why CASE                             one case: its rows, causes and a rerun alone, as JSON
  test [CRATE..]                       nextest (fast profile) on the given or affected crates
  tests --list | --suggest [QUERY]     find tests or explain what the current change reaches
  tests --audit | --ci GROUP           verify the test map or run one of its CI groups
  bench-loop                           the warm loop: rebuild, crate tests, hook, into
                                       plan/next/loop.tsv (budgets 20/60/10 s)
  slowest JUNIT..                      a suite's wall time and 10 slowest tests (Markdown)
  ci-wall                              ci.yml's wall time per finished run, into
                                       plan/next/ci-wall.tsv; fails at 10 min or more
  full                                 the whole front-end suite in the background, on copies
                                       of the built binaries
  gap [--fix]                          plan/next/gap.md's crate line counts, measured
  front [--record]                     the corpus's release front-end p95 and max against budget
  land                                 rebase on origin/main, arch --base origin/main, push
  prof -p PKG FILTER                   the filtered tests under perf record -g, hottest fns
  evidence [--days N]                  the last N days' `Class:` trailers per failure class, a
                                       todo for a recurring class no built check covers (JSON lines)
  commit-msg FILE                      the commit-msg hook's check: a `fix` commit names its class
  req [--list]                         requirements and use cases: shape check and summary
  run ARGS                             build cpl-driver from this checkout, then run it on ARGS
  dump FILE [--item GLOB] [--stage S]  each matching fn's IR after each stage, as JSON lines;
                                       --diff keeps only what each stage changed;
                                       --after-all adds each optimizer pass
  query FILE NAME[@GLOB] [--deps]      query NAME's answers once FILE is built, as JSON lines
  perf FILE [--by stage|key]           each query's own and total time building FILE, as JSON lines;
       [--release]                     --release times an optimized build (cargo profile ci)
       [--run [--input F]]             --run times one engine run on F (or stdin) per fn instead
  code FILE [--item GLOB]              each fn's heap copies, checks, allocations and calls left
                                       in its optimized code, as JSON lines
  perf FILE --diff REV [--runs N]      the same rows on REV's build against this checkout's,
                                       the most own time gained first
  fuzz [--seed S] [--count N] [--cxx]  generated programs on every backend; a cpl-fuzz/1 per
       [--for SECS] [--limit N]        finding, kept under target/fuzz/
  reduce FILE FINDING                  the smallest program that still shows the finding,
                                       written to target/reduce/; FINDING is (--has TEXT |
                                       --origin FILE:LINE | --differ ON) [--exit N] [--on ON]
  bisect FILE --good REV [--bad REV]   the first commit whose build shows reduce's FINDING,
       FINDING                         as one cpl-bisect/1 record; background: a build per try
  bisect FILE --opt FINDING            the optimizer transform (fn:pass) that first shows it
  signals [KIND]                       what the debugging tools can be asked, as JSON lines:
                                       commands, topics, events, queries, stages, flags, schemas
  exit [STEP|--all]                    a migration step's exit check (plan/next/migration.md)
  step start|exit STEP                 open a step, or close it once its exit check passes
                                       (plan/next/steps.tsv)
  step report                          each step's time against its size; flags over 2x
  same-ir REV [--only SUBSTR]         every case's diagnostics, emitted program and link's reach
       | --self-test                   on REV's build against this checkout's (link.md 7.1);
                                       background: builds REV once, runs each case 3 times
  work [--fix] [--time]                the reference files' query keys and C++ bytes against
                                       tests/metrics.toml; --time: cold check on release";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = repo_root();
    let rest = args.get(1..).unwrap_or(&[]);
    // A wrapper exits with the code of what it wraps (signals.md 1a, item 7).
    let wrapped = match args.first().map(String::as_str) {
        Some("run") => Some(runbin::main(&root, rest)),
        Some("dump") => Some(runbin::main(&root, &[&["dump".to_string()], rest].concat())),
        Some("query") => Some(runbin::main(
            &root,
            &[&["query".to_string()], rest].concat(),
        )),
        Some("perf") if rest.iter().any(|a| a == "--diff") => Some(perfdiff::main(&root, rest)),
        Some("perf") => {
            let rest: Vec<String> = rest.iter().filter(|a| *a != "--release").cloned().collect();
            let profile = (rest.len() < args.len() - 1).then_some(perfdiff::OPTIMIZED);
            let args = [&["perf".to_string()], &rest[..]].concat();
            Some(runbin::main_in(&root, &args, profile))
        }
        Some("code") => Some(runbin::main(&root, &[&["code".to_string()], rest].concat())),
        Some("why") => Some(why::main(&root, rest)),
        Some("fuzz") => Some(fuzz::main(&root, "fuzz", rest)),
        Some("reduce") => Some(fuzz::main(&root, "reduce", rest)),
        Some("bisect") => Some(bisect::main(&root, rest)),
        Some("health") => Some(cases_bin(&root, "health", rest)),
        Some("coverage") => Some(codecov::main(&root, rest)),
        Some("diags") => Some(cases_bin(&root, "diags", rest)),
        _ => None,
    };
    if let Some(code) = wrapped {
        return ExitCode::from(code);
    }
    let ok = match args.first().map(String::as_str) {
        Some("arch") => arch::main(&root, rest),
        Some("cases") => cases::main(&root, rest),
        Some("bench-loop") => loopbench::main(&root, rest),
        Some("check") => check::main(&root, rest),
        Some("ci-wall") => ciwall::main(&root, rest),
        Some("warm-check") => warmcheck::main(&root, rest),
        Some("slowest") => suites::slowest_main(rest),
        Some("test") => check::test_main(&root, rest),
        Some("tests") => suites::inventory(&root, rest),
        Some("full") => full::main(&root, rest),
        Some("gap") => gap::main(&root, rest),
        Some("front") => front::main(&root, rest),
        Some("land") => land::main(&root, rest),
        Some("prof") => prof::main(&root, rest),
        Some("req") => req::main(&root, rest),
        Some("signals") => signals::main(&root, rest),
        Some("exit") => exit::main(&root, rest),
        Some("evidence") => evidence::main(&root, rest),
        Some("commit-msg") => evidence::commit_msg_main(&root, rest),
        Some("step") => debt::step_main(&root, rest),
        Some("work") => work::main(&root, rest),
        Some("same-ir") => sameir::main(&root, rest),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn repo_root() -> PathBuf {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    here.parent()
        .expect("xtask sits in the repository root")
        .to_path_buf()
}

/// Runs `cmd` in `root`, returning its stdout when it succeeds.
pub fn output(root: &std::path::Path, cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd)
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Runs `cmd` in `root` with inherited output; whether it succeeded.
pub fn run(root: &std::path::Path, cmd: &str, args: &[&str]) -> bool {
    status(root, cmd, args) == 0
}

/// Exit code 101: the tool itself failed (signals.md 1a, item 7).
pub const EXIT_INTERNAL: u8 = 101;

/// The exit code of `cmd args` run in `root`; `EXIT_INTERNAL` when it can't start or a signal
/// ended it.
/// `cpl-cases SUB REST..`, its exit code passed through.
pub fn cases_bin(root: &std::path::Path, sub: &str, rest: &[String]) -> u8 {
    let mut cmd = vec![
        "run",
        "-q",
        "-p",
        "cpl-cases",
        "--bin",
        "cpl-cases",
        "--",
        sub,
    ];
    cmd.extend(rest.iter().map(String::as_str));
    status(root, "cargo", &cmd)
}

pub fn status(root: &std::path::Path, cmd: &str, args: &[&str]) -> u8 {
    let s = std::process::Command::new(cmd)
        .args(args)
        .current_dir(root)
        .status();
    let code = s.ok().and_then(|s| s.code());
    code.and_then(|c| u8::try_from(c).ok())
        .unwrap_or(EXIT_INTERNAL)
}
