//! What `cpl-dev` and the tests' `cpl-harness` read from their arguments alike: the file,
//! the judge, the std, the compile and what a run writes to stderr.
use cpl_base::build::Judge;
use cpl_driver::facade::{Entry, Program, Session, Snapshot, Verdict, World};
use cpl_driver::Form;
use cpl_ir::run::{HostFailure, Limits, EXIT_REFUSED, EXIT_REJECTED};
use std::path::Path;
use std::sync::Arc;

/// The binaries' allocator: malloc and free took a sixth of a worker's check.
#[cfg(not(target_arch = "wasm32"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Runs `f` on a thread whose stack is the run's (spec 9.6): `Limits::stack`, the judge's, the
/// number the C++ target and S19 report. The engine runs calls on its own frame stack and the
/// reference interpreter caps its depth to fit this one, so the run's own count is what runs
/// out (R0601). A stack the machine will not give is an error saying so.
pub fn on_run_stack<T: Send>(limits: Limits, f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        let spawned = (std::thread::Builder::new())
            .stack_size(usize::try_from(limits.stack).unwrap_or(usize::MAX))
            .spawn_scoped(s, f);
        match spawned {
            Ok(t) => t.join().unwrap_or_else(|p| match broken_pipe(&*p) {
                true => std::process::exit(cpl_ir::run::EXIT_BROKEN_PIPE),
                false => crate::log::exit(101),
            }),
            Err(e) => {
                let refused = HostFailure::Refused;
                eprintln!(
                    "cpl-dev: {}: {} MB: {e}",
                    refused.line(),
                    limits.stack >> 20
                );
                crate::log::exit(refused.exit());
            }
        }
    })
}

/// The limits of a run on the judge `--judge NAME=MB` names, or the generic judge's.
pub fn limits(args: &[String]) -> Limits {
    let at = args.iter().position(|a| a == "--judge");
    let given = at
        .and_then(|i| args.get(i + 1))
        .and_then(|j| judge_given(j));
    limits_on(given)
}

/// The limits of a run on the judge `NAME=MB` gives, or the generic judge's.
pub fn limits_on(given: Option<(&str, u64)>) -> Limits {
    let judge = given.map(|(name, memory_mb)| Judge {
        name: name.into(),
        memory_mb,
    });
    Limits::of(judge.as_ref())
}

pub fn has(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

/// FILE compiled as `--trace`, `--bodies`, `--judge` and `--std` say. A compile that rejects
/// or refuses it prints its diagnostics (as JSON lines with `--json`) and exits.
///
/// With it, the file's `@interactor` built as the judge's side, and its name (R06.4.3).
pub fn program_and_judge(
    args: &[String],
    usage: &str,
) -> (Arc<Program>, Option<(String, Arc<Program>)>) {
    let Some(path) = file(args) else {
        eprintln!("usage: {usage}");
        crate::log::exit(2);
    };
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        crate::log::exit(2);
    });
    let mut snapshot = judged(
        std_in_use(Snapshot::new(World::Disk), args).with_file(path, &src),
        args,
    );
    if has(args, "--trace") {
        snapshot = snapshot.traced();
    }
    if has(args, "--bodies") {
        snapshot = snapshot.with_bodies();
    }
    let limit = opt_limit(args);
    if let Some(n) = limit {
        snapshot = snapshot.with_opt_limit(n);
    }
    let session = open(snapshot, args);
    let built = |entry: &Entry| match session.program(path, entry) {
        Ok(c) => c,
        Err(ds) => {
            for d in ds.iter() {
                match has(args, "--json") {
                    true => println!("{}", d.json()),
                    false => eprintln!("{}", shown(d, args)),
                }
            }
            // The file's verdict is its program's; a judge it cannot build fails the run too.
            let refused = ds.iter().any(|d| d.is_refusal());
            crate::log::exit(match (code(session.verdict(path)), refused) {
                (0, true) => EXIT_REFUSED,
                (0, false) => EXIT_REJECTED,
                (c, _) => c,
            });
        }
    };
    let c = built(&Entry::Program);
    if let Some(n) = limit {
        let (all, last) = c.transforms();
        let last = last.map_or("null".into(), |l| format!("{l:?}"));
        eprintln!(
            "{{\"schema\":\"cpl-opt-limit/1\",\"limit\":{n},\"transforms\":{all},\"last\":{last}}}"
        );
    }
    crate::log::label_with(args, || session.labels(path));
    if has(args, "--work") {
        work(&session, &c);
    }
    let judge = cpl_driver::facade::interactor(&src).map(|name| {
        let j = built(&Entry::Interactor(name.clone()));
        (name, j)
    });
    (c, judge)
}

/// `--work`: the build's deterministic work, `NAME<TAB>COUNT` per line (check
/// counter.check-work): each query's keys, their total and the emitted C++'s bytes, then the
/// instance counts (counter.instances).
fn work(session: &Session, c: &Program) -> ! {
    let keys = session.keys();
    let total: usize = keys.values().sum();
    for (q, n) in &keys {
        let q = q.rsplit("::").next().unwrap_or(q);
        println!("query.{q}\t{n}");
    }
    println!("queries\t{total}\ncpp-bytes\t{}", c.cpp().len());
    print!("{}", c.counts());
    crate::log::exit(0)
}

/// 1: the program is rejected. 4: refused, which says nothing about the program, never the
/// built C++'s `EXIT_HOST_OVERFLOW` (6) for a host stack it outgrew.
pub fn code(v: Verdict) -> i32 {
    match v {
        Verdict::Accepted => 0,
        Verdict::Rejected => EXIT_REJECTED,
        Verdict::Refused => EXIT_REFUSED,
    }
}

/// What a run writes to stderr: its events, then its trap.
pub fn said(c: &Program, o: &cpl_driver::Outcome) -> String {
    let mut s = events(c, o);
    if let Some(t) = &o.trap {
        s += &c.said(t);
    }
    s
}

/// The events a run wrote, one line each.
pub fn events(c: &Program, o: &cpl_driver::Outcome) -> String {
    let funcs = c.form(Form::Raw).1;
    o.events.iter().map(|e| e.line(funcs) + "\n").collect()
}

/// What a run against the interactor writes to stderr, with the code it exits with: the
/// solution's events, then the verdict (R06.4.3).
pub fn ruled(
    c: &Program,
    (name, j): &(String, Arc<Program>),
    r: &cpl_driver::interact::Ruling,
) -> (String, Option<i32>) {
    let shown = |t: &cpl_driver::Trap, solution: bool| if solution { c.said(t) } else { j.said(t) };
    let said = events(c, &r.solution) + &cpl_driver::interact::verdict(name, r, shown);
    let failed = r.solution.trap.is_some() || r.judge.trap.is_some();
    (said, failed.then_some(cpl_ir::run::EXIT_TRAPPED))
}

/// The flags that take the next argument as their value.
const VALUED: [&str; 12] = [
    "--log",
    "--edit",
    "--by",
    "--input",
    "--opt-limit",
    "--log-limit",
    "--std",
    "--judge",
    "--within",
    "--stage",
    "--item",
    "--limit",
];

/// A session for `snapshot`, logging to stderr what `--log` asks for.
pub fn open(snapshot: Snapshot, args: &[String]) -> Session {
    match crate::log::sink(args) {
        Some(sink) => Session::logged(snapshot, sink),
        None => Session::open(snapshot),
    }
}

/// `d` as printed; under `--log diag` with the compiler line that made it.
pub fn shown(d: &cpl_driver::Diag, args: &[String]) -> String {
    match (d.origin.as_deref(), crate::log::diag(args)) {
        (Some(o), true) => format!("{d}\n  = from: {o}"),
        _ => d.to_string(),
    }
}

/// The one argument that is neither a flag nor a flag's value.
pub fn file(args: &[String]) -> Option<&String> {
    positional(args).first().copied()
}

/// The arguments that are neither a flag nor a valued flag's value: a command checks their
/// count, so a stray word is refused, never ignored.
pub fn positional(args: &[String]) -> Vec<&String> {
    let value = |i: usize| i > 0 && VALUED.contains(&args[i - 1].as_str());
    (args.iter().enumerate())
        .filter(|&(i, a)| !a.starts_with("--") && !value(i))
        .map(|(_, a)| a)
        .collect()
}

/// Whether a panic is std's on a write to a closed stdout or stderr (`cpl-driver .. | head`):
/// the reader left, which is no internal error.
pub fn broken_pipe(payload: &(dyn std::any::Any + Send)) -> bool {
    let text = (payload.downcast_ref::<String>().map(String::as_str))
        .or_else(|| payload.downcast_ref::<&str>().copied());
    text.is_some_and(|t| t.starts_with("failed printing to std") && t.contains("Broken pipe"))
}

/// `--opt-limit N`: run only the optimizer's first N transforms, saying on stderr how many there
/// are and which ran last (`cpl-opt-limit/1`), for `xtask bisect --opt`.
fn opt_limit(args: &[String]) -> Option<usize> {
    let i = args.iter().position(|a| a == "--opt-limit")?;
    match args.get(i + 1).map(|n| n.parse()) {
        Some(Ok(n)) => Some(n),
        _ => {
            eprintln!("cpl-dev: --opt-limit takes a count");
            crate::log::exit(2);
        }
    }
}

/// `snapshot` built for the judge `--judge NAME=MB` names; the caller resolves it.
pub fn judged(snapshot: Snapshot, args: &[String]) -> Snapshot {
    let at = args.iter().position(|a| a == "--judge");
    match at
        .and_then(|i| args.get(i + 1))
        .map(|j| (j, judge_given(j)))
    {
        Some((_, Some((name, mb)))) => snapshot.with_judge(name, mb),
        Some((j, None)) => {
            eprintln!("cpl-dev: `--judge {j}` is not NAME=MB");
            crate::log::exit(2);
        }
        None => snapshot,
    }
}

pub fn judge_given(j: &str) -> Option<(&str, u64)> {
    let (name, mb) = j.split_once('=')?;
    Some((name, mb.parse().ok()?))
}

/// `snapshot` checked against the std in the directory `--std DIR` names, read now, or else the
/// one this binary carries.
pub fn std_in_use(snapshot: Snapshot, args: &[String]) -> Snapshot {
    let at = args.iter().position(|a| a == "--std");
    match at.and_then(|i| args.get(i + 1)) {
        Some(dir) => snapshot.with_std_dir(Path::new(dir)),
        None => snapshot,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn a_valued_flag_s_value_is_no_positional_and_a_stray_word_is() {
        let a = args("a.cp --by stage --input in.txt --limit 3");
        assert_eq!(positional(&a), vec!["a.cp"]);
        assert_eq!(file(&a).map(String::as_str), Some("a.cp"));
        assert_eq!(positional(&args("a.cp b.cp --check")).len(), 2);
    }

    #[test]
    fn only_std_s_write_to_a_closed_pipe_is_a_broken_pipe() {
        let closed: Box<dyn std::any::Any + Send> = Box::new(String::from(
            "failed printing to stdout: Broken pipe (os error 32)",
        ));
        assert!(broken_pipe(&*closed));
        let other: Box<dyn std::any::Any + Send> = Box::new("index out of bounds");
        assert!(!broken_pipe(&*other));
        let named: Box<dyn std::any::Any + Send> = Box::new(String::from("Broken pipe in a fn"));
        assert!(!broken_pipe(&*named));
    }
}
