//! A session's run is the one-shot run (check case.session-agree): on every case the compiler
//! builds, on the reference interpreter and the engine, a session ends as the one-shot run does
//! whether it runs whole, in slices with a cancel between two of them, or back from a
//! checkpoint taken halfway after it ran on to the end.
//!
//! A run is compared over its first `BUDGET` steps: a case that runs longer is compared where
//! each way of running stands after that many, so the check takes the same time on every
//! machine and a case that never ends (a time-limit case) still has its prefix compared.
//!
//! `diag_spans` runs it on each case beside the editor's checks, so a case's answers are
//! computed once for both.

use cpl_api::dev::Build;
use cpl_api::{FileId, Snapshot};
use cpl_cases::{header_input, parse_header, Expect};
use cpl_ir::run::{Io, Outcome, RunInput};
use cpl_ir::session::{Backend, Ran, Session};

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

/// Where a session on `file`, as `snap` builds it, ends otherwise than the one-shot run on
/// either backend: `None` when the case expects a diagnostic or does not build.
pub(crate) fn agree(id: &str, text: &str, snap: &Snapshot, file: &FileId) -> Option<Vec<String>> {
    if matches!(parse_header(text), Ok(Expect::Diag { .. }) | Err(_)) {
        return None;
    }
    let p = snap.build(file, &Build::default()).unwrap().ok()?;
    let bytes = header_input(text);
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
                found.push(format!("{id}: the interpreter, {f}"));
            }
            let engine = p.engine();
            for f in disagree(&engine, &input, &|| Some(p.run_on(input()))) {
                found.push(format!("{id}: the engine, {f}"));
            }
            found
        });
        let found = found.expect("a run's stack").join();
        found.unwrap_or_else(|_| vec![format!("{id}: a session panicked")])
    });
    Some(found)
}
