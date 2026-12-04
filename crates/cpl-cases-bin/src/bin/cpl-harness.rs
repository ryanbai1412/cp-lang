//! The tests' harness binary, never shipped, and the one binary the case runner drives: every
//! `cpl-dev` command, plus the reference interpreter the tests hold the engine and the C++ to.
//! `cpl-harness --build-id` prints the hash of the sources it was built from
//! (`cpl_build_id::tree::of`), which the runner checks against the checkout.
//!
//! `cpl-harness FILE --raw|--canonical [--json] [--trace] [--bodies] [--judge NAME=MB]
//! [--std DIR]` runs FILE on stdin and stdout, streamed, on the reference interpreter, over the raw or the
//! canonical instances; it exits as `cpl-dev` does.
//!
//! `cpl-harness FILE --raw|--canonical|--engine --steps N` runs it on that backend for at most N
//! steps: one that reaches N says so and exits 3, as `cpl run --steps N` does (spec/tools/cli.md).
//!
//! `cpl-harness --all --within MS [--trace]` reads std once and then, for each
//! `FILE<TAB>DIR[<TAB>JUDGE=MB]` line on stdin, compiles FILE against it and runs it on
//! `DIR/in`. It writes into DIR the rejected compile's `compiled.out` (its diagnostics as
//! `--json` prints them) and then `compiled.code`, or, for each of `raw`, `canonical` and
//! `engine`, the run's `.out`, `.err` and then `.code`, then `c++` and `error-typed`, and
//! last `front.ms`, the compile's wall time against the shared std (also written as soon as
//! the compile ends, so a run that ends the process leaves it; written last again so a kept
//! run's copy never stands for it); then it prints `done`. A run that passes MS (less its compile)
//! ends the process, leaving it and the rest unwritten. A run deeper than the reference interpreter's depth cap exits 5, its
//! `.code` 5: too deep to compare, which the tests count apart. These runs are untraced, as a
//! judge runs the program. With `--trace` each form then runs again traced, writing
//! `NAME.events`; past its budget (`TRACED` times a run's) it writes `events.timeout` and ends
//! the process, which skips the event comparison and leaves the verdicts standing.
#[path = "cpl-dev/check.rs"]
mod check;
#[path = "cpl-dev/cli.rs"]
mod cli;
#[path = "cpl-dev/cmd.rs"]
mod cmd;
#[path = "cpl-dev/code.rs"]
mod code;
#[path = "cpl-dev/dump.rs"]
mod dump;
#[path = "cpl-dev/emitted.rs"]
mod emitted;
#[path = "cpl-dev/log.rs"]
mod log;
#[path = "cpl-dev/out.rs"]
mod out;
#[path = "cpl-dev/perf.rs"]
mod perf;
#[path = "cpl-dev/query.rs"]
mod query;

use cli::{code, has, judge_given, judged, now, said, std_in_use, with};
use cpl_api::dev::{self, Build, DbSetup, Entry, Judge, Program};
use cpl_api::{Change, Config, FileId, Workspace};
use cpl_base::build::Checks;
use cpl_base::tool::World;
use cpl_driver::Form;
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::time::Duration;

/// What a run past the reference interpreter's depth cap says (exit 5).
const TOO_DEEP: &str =
    "cpl-harness: past the reference interpreter's depth cap, too deep to compare";

const USAGE: &str = "cpl-harness --build-id | CPL-NEXT-ARGS | FILE --raw|--canonical [--json] [--trace] [--bodies] [--judge NAME=MB] [--std DIR] | FILE --raw|--canonical|--engine --steps N | --all --within MS [--trace] [--release]";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if has(&args, "--build-id") {
        return println!("{}", env!("CPL_TREE_ID"));
    }
    if has(&args, "--all") {
        let at = args.iter().position(|a| a == "--within");
        let Some(ms) = at.and_then(|i| args.get(i + 1)?.parse().ok()) else {
            eprintln!("usage: {USAGE}");
            std::process::exit(2);
        };
        return every_case(Duration::from_millis(ms), has(&args, "--trace"), &args);
    }
    cli::on_run_stack(cli::limits(&args), || one(&args))
}

/// FILE run on the reference interpreter.
fn one(args: &[String]) {
    let at = args.iter().position(|a| a == "--steps");
    if let Some(given) = at.map(|i| args.get(i + 1).and_then(|n| n.parse().ok())) {
        let Some(steps) = given else {
            eprintln!("usage: {USAGE}");
            std::process::exit(2);
        };
        return budgeted(args, steps);
    }
    let form = match (has(args, "--raw"), has(args, "--canonical")) {
        (true, false) => Form::Raw,
        (false, true) => Form::Canonical,
        (true, true) => {
            eprintln!("usage: {USAGE}");
            std::process::exit(2);
        }
        (false, false) => return cmd::main(args),
    };
    let (c, judge) = cli::program_and_judge(args, USAGE);
    let run = |c: &Program, input| {
        let (p, fs) = c.form(form);
        cpl_interp::run(p, fs, input).unwrap_or_else(|_| {
            eprintln!("{TOO_DEEP}");
            std::process::exit(5);
        })
    };
    // A file with an `@interactor` runs against it, stdin its hidden test (R06.4.3).
    if let Some(judge) = &judge {
        let mut hidden = Vec::new();
        let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut hidden);
        let echo = Box::new(std::io::stdout());
        let r = cpl_driver::interact::judged(&c, &judge.1, &hidden, echo, &run);
        let r = r.unwrap_or_else(|e| {
            eprintln!("cpl-harness: {e}");
            std::process::exit(2);
        });
        let (said, failed) = cli::ruled(&c, judge, &r);
        eprint!("{said}");
        if failed.is_some() {
            std::process::exit(3);
        }
        return;
    }
    // Output goes to stdout as the program flushes and reads, as `cpl-dev`'s does.
    let o = run(
        &c,
        c.streamed(Box::new(std::io::stdin()), Box::new(std::io::stdout())),
    );
    eprint!("{}", said(&c, &o));
    if o.trap.is_some() {
        std::process::exit(3);
    }
}

/// FILE run for at most `steps` steps on the backend `--raw`, `--canonical` or `--engine` names.
fn budgeted(args: &[String], steps: u64) {
    use cpl_ir::session::{Backend, Ran};
    let flags = ["--raw", "--canonical", "--engine"].map(|f| has(args, f));
    let (c, _) = cli::program_and_judge(args, USAGE);
    let (interp, engine);
    let backend: &dyn Backend = match flags {
        [true, false, false] | [false, true, false] => {
            let (p, fs) = c.form(if flags[0] { Form::Raw } else { Form::Canonical });
            interp = cpl_interp::Interp::new(p, fs);
            &interp
        }
        [false, false, true] => {
            engine = c.engine();
            &engine
        }
        _ => {
            eprintln!("usage: {USAGE}");
            std::process::exit(2);
        }
    };
    let input = c.streamed(Box::new(std::io::stdin()), Box::new(std::io::stdout()));
    let mut run = backend.start(input);
    match run.step(steps) {
        Ran::TooDeep if flags[2] => {
            eprintln!("error: stack overflow: the calls went deeper than the engine allows");
            std::process::exit(3);
        }
        Ran::TooDeep => {
            eprintln!("{TOO_DEEP}");
            std::process::exit(5);
        }
        Ran::Paused | Ran::Cancelled => {
            eprintln!("error: the run reached its limit of {steps} steps");
            std::process::exit(3);
        }
        Ran::Ended => {
            let o = run.outcome();
            eprint!("{}", said(&c, &o));
            if o.trap.is_some() {
                std::process::exit(3);
            }
        }
    }
}

/// The reference interpreter's run of `c`'s `form`.
fn oracle(
    c: &Program,
    form: Form,
    input: &str,
) -> Result<cpl_driver::Outcome, cpl_interp::TooDeep> {
    let (p, fs) = c.form(form);
    cpl_interp::run(p, fs, c.input(input))
}

/// A traced run's budget, in untraced runs': showing a value runs its `trace` fn in CP, so a
/// traced run takes about five times an untraced one (std-models/graph-misc: 3.8 s and 18.4 s
/// on a debug build), and its event stream is a check of the engines, not of the program.
const TRACED: u32 = 4;

/// The forms `--all` runs, by the name each writes under: `None` is the engine.
const FORMS: [(&str, Option<Form>); 3] = [
    ("raw", Some(Form::Raw)),
    ("canonical", Some(Form::Canonical)),
    ("engine", None),
];

/// A compiled case: its program, and its `@interactor`'s by name.
type Built = (Arc<Program>, Option<(String, Arc<Program>)>);

/// A worker whose runner is killed stops at once, not after the case it is compiling: a
/// killed run leaves no worker behind still using the cores.
fn exit_with_parent() {
    #[cfg(unix)]
    {
        let parent = std::os::unix::process::parent_id();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(200));
            if std::os::unix::process::parent_id() != parent {
                std::process::exit(101);
            }
        });
    }
}

/// The file the warm session checks std beside, before any case.
const WARM: &str = "<warm>.cp";

/// `--all`: every case on stdin compiled against one check of std.
fn every_case(limit: Duration, events: bool, args: &[String]) {
    exit_with_parent();
    let config = judged(Config::new(World::Disk), args);
    let mut ws = Workspace::with_db(config, std_in_use(args), DbSetup::default());
    let after = |flag: &str| {
        let at = args.iter().position(|a| a == flag)?;
        args.get(at + 1).cloned()
    };
    let kept = after("--keep").zip(after("--key"));
    let release = has(args, "--release");
    // Std is checked once, in the workspace every case joins: a case changes only its own file.
    let warm = FileId::new(WARM);
    ws.apply(vec![Change::SetText {
        file: warm.clone(),
        text: "print(1)\n".into(),
    }]);
    let _ = now(ws.snapshot().build(&warm, &Build::default()));
    ws.apply(vec![Change::Remove { file: warm }]);
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let mut fields = line.split('\t');
        let (Some(path), Some(dir), judge) = (fields.next(), fields.next(), fields.next()) else {
            eprintln!("cpl-harness --all: `{line}` is not FILE<TAB>DIR[<TAB>JUDGE=MB]");
            std::process::exit(2);
        };
        let started = std::time::Instant::now();
        let dir = Path::new(dir);
        let (src, input) = match (
            std::fs::read_to_string(path),
            std::fs::read_to_string(dir.join("in")),
        ) {
            (Ok(src), Ok(input)) => (src, input),
            (Err(e), _) | (_, Err(e)) => {
                eprintln!("cpl-harness --all: {line}: {e}");
                std::process::exit(2);
            }
        };
        let given = judge.and_then(judge_given);
        let file = FileId::new(path);
        let text = src.as_str().into();
        ws.apply(vec![Change::SetText {
            file: file.clone(),
            text,
        }]);
        let snapshot = ws.snapshot();
        cli::on_run_stack(cli::limits_on(given), || {
            let flags = Build {
                judge: given.map(|(name, memory_mb)| Judge {
                    name: name.into(),
                    memory_mb,
                }),
                ..Build::default()
            };
            let build =
                |flags: &Build, entry: &Entry| now(snapshot.build(&file, &with(flags, entry)));
            // A compile past the case's whole limit is a hang: the case is a timeout, said
            // now rather than when the harness gives up on the worker.
            let compiled = watchdog(limit, dir.join("timeout"));
            // A file with an `@interactor` runs against it (R06.4.3).
            let interactor = match dev::interactor(&src) {
                None => Ok(None),
                Some(n) => build(&flags, &Entry::Interactor(n.clone())).map(|j| Some((n, j))),
            };
            let program = build(&flags, &Entry::Program);
            drop(compiled);
            let traced = || -> Option<Built> {
                let traced = Build {
                    events: true,
                    ..flags.clone()
                };
                let traced = events.then_some(traced)?;
                let program = build(&traced, &Entry::Program).ok()?;
                let interactor = match dev::interactor(&src) {
                    None => None,
                    Some(n) => Some((n.clone(), build(&traced, &Entry::Interactor(n)).ok()?)),
                };
                Some((program, interactor))
            };
            // `--release`: the program's C++ as a release build makes it, for the release lane.
            let released = || -> Option<String> {
                let release = Build {
                    checks: Some(Checks::RELEASE),
                    ..flags.clone()
                };
                Some(build(&release, &Entry::Program).ok()?.cpp())
            };
            let released = release.then_some(&released as &dyn Fn() -> Option<String>);
            let front = started.elapsed().as_millis();
            write(dir, "front.ms", &front.to_string());
            match (program, interactor) {
                (Ok(c), Ok(interactor)) => {
                    write(dir, "counts", &c.counts());
                    let budget = limit.saturating_sub(started.elapsed());
                    let c = (&*c, interactor.as_ref());
                    match &kept {
                        Some((root, key)) => {
                            let ms = limit.as_millis().to_string();
                            let given = [key, path, &src, judge.unwrap_or(""), &ms];
                            let given = (given, events);
                            let root = Path::new(root);
                            kept_forms(c, (&traced, released), dir, budget, &input, root, given);
                        }
                        None => every_form(c, (&traced, released), dir, budget, &input),
                    }
                }
                (Err(ds), _) | (_, Err(ds)) => {
                    let out: String = (ds.iter()).map(|d| d.json() + "\n").collect();
                    write(dir, "compiled.out", &out);
                    // The file's verdict is its program's; a judge it cannot build fails it too.
                    let refused = ds.iter().any(|d| d.is_refusal());
                    let code = match (code(now(snapshot.verdict(&file, &flags))), refused) {
                        (0, true) => 4,
                        (0, false) => 1,
                        (c, _) => c,
                    };
                    write(dir, "compiled.code", &code.to_string());
                }
            }
            write(dir, "front.ms", &front.to_string());
        });
        ws.apply(vec![Change::Remove { file }]);
        let mut stdout = std::io::stdout().lock();
        if writeln!(stdout, "done")
            .and_then(|()| stdout.flush())
            .is_err()
        {
            return;
        }
    }
}

/// A compile watchdog: unless the sender is dropped within `limit`, it writes `compile` to
/// `stopped` and ends the process.
fn watchdog(limit: Duration, stopped: std::path::PathBuf) -> std::sync::mpsc::Sender<()> {
    let (compiled, compiling) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        if let Err(RecvTimeoutError::Timeout) = compiling.recv_timeout(limit) {
            let _ = std::fs::write(&stopped, "compile");
            std::process::exit(0)
        }
    });
    compiled
}

/// `--keep ROOT --key KEY`: a case whose code, input and `given` match a kept run's gets that
/// run's files again, with a `kept` file; any other is run, and kept if it finished. KEY names
/// the runtime crates, so a change to them misses every kept run; the release C++ is keyed
/// itself, since lowering at the release check set can change while the checked code doesn't.
fn kept_forms(
    c: (&Program, Option<&(String, Arc<Program>)>),
    later: Later,
    dir: &Path,
    budget: Duration,
    input: &str,
    root: &Path,
    given: ([&str; 5], bool),
) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let released = later.1.map(|r| r());
    (
        given,
        &released,
        input,
        c.0.emitted(),
        c.1.map(|(n, j)| (n, j.emitted())),
    )
        .hash(&mut h);
    let name = format!("{:016x}", h.finish());
    if copied(&root.join(&name), dir) {
        write(dir, "kept", "");
        return;
    }
    let again = || released.clone().flatten();
    let later = (
        later.0,
        later.1.map(|_| &again as &dyn Fn() -> Option<String>),
    );
    every_form(c, later, dir, budget, input);
    let fresh = root.join(format!("{name}.{}", std::process::id()));
    let stored = std::fs::create_dir_all(&fresh).is_ok()
        && copied(dir, &fresh)
        && std::fs::rename(&fresh, root.join(&name)).is_ok();
    if !stored {
        let _ = std::fs::remove_dir_all(&fresh);
    }
}

/// Every file of `from` copied into `to` (a kept run's input is the case's, since the input is
/// in its key); false if `from` is not there.
fn copied(from: &Path, to: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(from) else {
        return false;
    };
    (entries.flatten()).all(|e| std::fs::copy(e.path(), to.join(e.file_name())).is_ok())
}

fn write(dir: &Path, name: &str, text: &str) {
    if let Err(e) = std::fs::write(dir.join(name), text) {
        eprintln!("cpl-dev: {}: {e}", dir.display());
        std::process::exit(2);
    }
}

/// The builds a case's forms make only when asked: traced, and as a release build (`--release`).
type Later<'a> = (
    &'a dyn Fn() -> Option<Built>,
    Option<&'a dyn Fn() -> Option<String>>,
);

/// Each form run in turn on one compile, as `--all` says. A watchdog gives every run `budget`,
/// the time a process of its own would have had after compiling.
fn every_form(
    (c, interactor): (&Program, Option<&(String, Arc<Program>)>),
    (traced, released): Later,
    dir: &Path,
    budget: Duration,
    input: &str,
) {
    // Says the case passed its limit, so the harness doesn't rerun the forms left unwritten
    // and judge what they print under a load the limit never allowed for.
    let done = form_watchdog(budget, dir.join("timeout"));
    let write = |name: &str, text: &str| write(dir, name, text);
    for (name, form) in FORMS {
        let (out, said, code) = match run_form((c, interactor), form, input) {
            Ok((o, said)) => (o.output, said, if o.trap.is_some() { "3" } else { "0" }),
            Err(cpl_interp::TooDeep) => (String::new(), format!("{TOO_DEEP}\n"), "5"),
        };
        write(&format!("{name}.out"), &out);
        write(&format!("{name}.err"), &said);
        write(&format!("{name}.code"), code);
        let _ = done.send(());
    }
    write("c++", &c.cpp());
    if let Some(cpp) = released.and_then(|r| r()) {
        write("release.c++", &cpp);
    }
    if let Some((_, j)) = interactor {
        write("judge.c++", &j.cpp());
    }
    write("error-typed", &c.error_typed().join("\n"));
    drop(done);
    event_forms(traced, dir, budget * TRACED, input);
}

/// Each form run again traced, writing its event stream as `NAME.events` for the harness to
/// compare; past `budget` the watchdog writes `events.timeout` and ends the process.
fn event_forms(traced: &dyn Fn() -> Option<Built>, dir: &Path, budget: Duration, input: &str) {
    let done = form_watchdog(budget, dir.join("events.timeout"));
    let Some((c, interactor)) = traced() else {
        return;
    };
    for (name, form) in FORMS {
        let events = match run_form((&c, interactor.as_ref()), form, input) {
            Ok((o, _)) => cli::events(&c, &o),
            Err(cpl_interp::TooDeep) => format!("{TOO_DEEP}\n"),
        };
        write(dir, &format!("{name}.events"), &events);
        let _ = done.send(());
    }
}

/// A watchdog over runs that each send on the returned channel when done: a run that passes
/// `budget` writes `run` to `stopped` and ends the process.
fn form_watchdog(budget: Duration, stopped: std::path::PathBuf) -> std::sync::mpsc::Sender<()> {
    let (done, finished) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || loop {
        match finished.recv_timeout(budget) {
            Ok(()) => {}
            Err(RecvTimeoutError::Timeout) => {
                let _ = std::fs::write(&stopped, "run");
                std::process::exit(0)
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    });
    done
}

/// One form's run, with what it says on stderr.
fn run_form(
    (c, interactor): (&Program, Option<&(String, Arc<Program>)>),
    form: Option<Form>,
    input: &str,
) -> Result<(cpl_driver::Outcome, String), cpl_interp::TooDeep> {
    match (form, interactor) {
        (form, Some(judge)) => against(c, judge, form, input),
        (Some(form), None) => oracle(c, form, input).map(|o| {
            let said = said(c, &o);
            (o, said)
        }),
        (None, None) => {
            let o = c.run(input);
            let said = said(c, &o);
            Ok((o, said))
        }
    }
}

/// `c` run against its `@interactor` in `form`, or on the engine for none: the solution's
/// outcome, its trap standing for either side's (`cli::ruled`), and what the run says.
fn against(
    c: &Program,
    judge: &(String, Arc<Program>),
    form: Option<Form>,
    input: &str,
) -> Result<(cpl_driver::Outcome, String), cpl_interp::TooDeep> {
    let deep = std::sync::atomic::AtomicBool::new(false);
    let run = |p: &Program, i| match form {
        None => p.run_on(i),
        Some(form) => {
            let (prog, fs) = p.form(form);
            cpl_interp::run(prog, fs, i).unwrap_or_else(|_| {
                deep.store(true, std::sync::atomic::Ordering::Relaxed);
                cpl_driver::Outcome {
                    events: Vec::new(),
                    output: String::new(),
                    trap: None,
                }
            })
        }
    };
    let sink = Box::new(std::io::sink());
    let r = cpl_driver::interact::judged(c, &judge.1, input.as_bytes(), sink, &run);
    let r = r.unwrap_or_else(|e| {
        eprintln!("cpl-harness: {e}");
        std::process::exit(2);
    });
    if deep.into_inner() {
        return Err(cpl_interp::TooDeep);
    }
    let (said, failed) = cli::ruled(c, judge, &r);
    let cpl_driver::interact::Ruling {
        solution, judge, ..
    } = r;
    let trap = failed.and(solution.trap.or(judge.trap));
    let o = cpl_driver::Outcome {
        trap,
        events: solution.events,
        output: solution.output,
    };
    Ok((o, said))
}
