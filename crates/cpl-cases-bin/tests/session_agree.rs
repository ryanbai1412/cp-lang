//! A session's run is the one-shot run (check case.session-agree): on every case the compiler
//! builds, on the reference interpreter and the engine, a session ends as the one-shot run does
//! whether it runs whole, in slices with a cancel between two of them, or back from a
//! checkpoint taken halfway after it ran on to the end.
//!
//! A run is compared over its first `BUDGET` steps: a case that runs longer is compared where
//! each way of running stands after that many, so the check takes the same time on every
//! machine and a case that never ends (a time-limit case) still has its prefix compared.

use cpl_api::dev::Build;
use cpl_api::{Change, FileId, Workspace};
use cpl_cases::run::all_cases;
use cpl_cases::shard::{in_shard, shard_spec};
use cpl_cases::{header_input, parse_header, Expect};
use cpl_ir::run::{Io, Outcome, RunInput};
use cpl_ir::session::{Backend, Ran, Session};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The steps of a run the check compares: 96% of the cases' runs end within them, and the
/// slowest case's whole check takes about a second unoptimized.
const BUDGET: u64 = 1 << 18;

/// Where a run stands, as every way of running it must agree: how its last step returned, and
/// what it wrote, fired and trapped in so far.
fn stands(ran: Ran, s: Box<dyn Session + '_>) -> String {
    match ran {
        Ran::TooDeep => "too deep for the interpreter".into(),
        Ran::Ended | Ran::Paused | Ran::Cancelled => {
            let o: Outcome = s.outcome();
            format!("{ran:?}\n{:?}\n{:?}\n{:?}", o.output, o.trap, o.events)
        }
    }
}

/// Runs `s` on to `to` steps in slices of `slice`, growing fourfold, or to its end before.
fn slices(s: &mut dyn Session, to: u64, mut slice: u64) -> Ran {
    loop {
        let left = to.saturating_sub(s.steps());
        match s.step(slice.min(left)) {
            Ran::Paused if left > slice => slice = slice.saturating_mul(4),
            ran => return ran,
        }
    }
}

/// Where each way of running a session on `b` first stands otherwise than one stepped whole,
/// and where that one stands otherwise than the one-shot run `once` (when it ends in budget).
fn disagree(
    b: &dyn Backend,
    input: &dyn Fn() -> RunInput,
    once: &dyn Fn() -> Option<Outcome>,
) -> Vec<String> {
    let mut whole = b.start(input());
    let ran = whole.step(BUDGET);
    let steps = whole.steps();
    let want = stands(ran, whole);
    let mut out = Vec::new();
    if ran == Ran::Ended || ran == Ran::TooDeep {
        let got = match once() {
            Some(o) => format!("Ended\n{:?}\n{:?}\n{:?}", o.output, o.trap, o.events),
            None => "too deep for the interpreter".into(),
        };
        if got != want {
            out.push(format!(
                "the one-shot run: {got}\nnot the session's\n{want}"
            ));
        }
    }
    let mut agree = |how: &str, got: String| {
        if got != want {
            out.push(format!("{how}: {got}\nnot\n{want}"));
        }
    };

    // A run that ended in budget is run on past its last step, to its end.
    let to = if ran == Ran::Paused { steps } else { u64::MAX };
    let mut s = b.start(input());
    let mut ran = s.step(to.min(1));
    if ran == Ran::Paused {
        s.cancel().cancel();
        match s.step(u64::MAX) {
            Ran::Cancelled => ran = slices(&mut *s, to, 4),
            other => agree("cancelled", format!("{other:?}")),
        }
    }
    agree("in slices, cancelled after the first", stands(ran, s));

    let mut s = b.start(input());
    let half = s.step(steps / 2);
    let c = s.snapshot();
    s.step(to.saturating_sub(s.steps()));
    let ran = match s.restore(&c) {
        Ok(()) if s.steps() == steps / 2 => match half {
            Ran::Paused => s.step(to.saturating_sub(s.steps())),
            ran => ran,
        },
        Ok(()) => Ran::Cancelled,
        Err(_) => Ran::TooDeep,
    };
    agree("back from a checkpoint halfway", stands(ran, s));
    out
}

/// The cases a thread's database builds before it starts afresh: about 8 MB each.
const WARM_FOR: usize = 64;

#[test]
fn every_session_ends_as_the_one_shot_run() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.parent().and_then(Path::parent).unwrap();
    // CI splits the cases into the conformance run's shards; `CPL_NEXT_ONLY` narrows them for
    // a quick local loop.
    let only = cpl_env::NEXT_ONLY.text();
    let shard = cpl_env::NEXT_SHARD.text().map(|s| shard_spec(&s));
    let cases: Vec<(String, PathBuf)> = all_cases(root)
        .into_iter()
        .filter(|(id, _)| {
            only.as_ref()
                .is_none_or(|o| o.split(',').any(|p| id.contains(p)))
        })
        .filter(|(id, _)| shard.is_none_or(|(i, n)| in_shard(id, i, n)))
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = AtomicUsize::new(0);
    let (seen, failures): (Vec<usize>, Vec<Vec<String>>) = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..threads)
            .map(|_| sc.spawn(|| agree_on(&cases, &next)))
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).unzip()
    });
    let failures: Vec<String> = failures.into_iter().flatten().collect();
    assert!(seen.iter().sum::<usize>() > 0, "no case builds");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The cases this thread takes from `cases`, the next not taken each time: how many build,
/// and where a session disagrees on one.
fn agree_on(cases: &[(String, PathBuf)], next: &AtomicUsize) -> (usize, Vec<String>) {
    let (mut seen, mut failures) = (0, Vec::new());
    let mut warm: Option<(Workspace, usize)> = None;
    while let Some((id, file)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        if matches!(parse_header(&text), Ok(Expect::Diag { .. }) | Err(_)) {
            continue;
        }
        let path = file.to_string_lossy().into_owned();
        // A database per thread checks std once for `WARM_FOR` cases, not once a case; it
        // keeps a file's answers after the file goes, so it starts afresh after them.
        let (mut ws, n) = match warm.take() {
            Some((w, n)) if n < WARM_FOR => (w, n),
            Some(_) | None => (Workspace::disk(), 0),
        };
        let file = FileId::new(&path);
        let set = Change::SetText {
            file: file.clone(),
            text: text.as_str().into(),
        };
        ws.apply(vec![set]);
        let built = ws.snapshot().build(&file, &Build::default()).unwrap();
        ws.apply(vec![Change::Remove { file }]);
        warm = Some((ws, n + 1));
        let Ok(p) = built else {
            continue;
        };
        seen += 1;
        let bytes = header_input(&text);
        let input = || RunInput {
            io: Io::Fixed(bytes.clone()),
            ..p.input("")
        };
        // The interpreter walks a run on the host stack and caps its depth to fit the run's
        // (`Limits::oracle_depth`), as `cpl-dev` runs it.
        let stack = usize::try_from(input().limits.stack).unwrap_or(usize::MAX);
        let found = std::thread::scope(|sc| {
            let run = std::thread::Builder::new().stack_size(stack);
            let found = run.spawn_scoped(sc, || {
                let (prog, fs) = p.form(cpl_driver::Form::Raw);
                let interp = cpl_interp::Interp::new(prog, fs);
                let mut found = Vec::new();
                for f in disagree(&interp, &input, &|| cpl_interp::run(prog, fs, input()).ok()) {
                    found.push(format!("{}: the interpreter, {f}", id));
                }
                let engine = p.engine();
                for f in disagree(&engine, &input, &|| Some(p.run_on(input()))) {
                    found.push(format!("{}: the engine, {f}", id));
                }
                found
            });
            let found = found.expect("a run's stack").join();
            found.unwrap_or_else(|_| vec![format!("{}: a session panicked", id)])
        });
        failures.extend(found);
    }
    (seen, failures)
}
