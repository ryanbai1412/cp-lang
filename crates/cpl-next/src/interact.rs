//! A run against the file's `@interactor` (R06.4.3): the solution and the judge on threads of
//! their own, each reading what the other prints as it flushes.

use crate::facade::Program;
use crate::{Outcome, Trap};
use cpl_next_ir::ops::Fault;
use cpl_next_ir::run::{Io, RunInput};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// How a run against the interactor ended: each side's outcome, and the lines the solution
/// printed.
pub struct Ruling {
    pub solution: Outcome,
    pub judge: Outcome,
    pub lines: usize,
}

/// Where the solution's output goes: to the judge, a copy to `echo`, its lines counted. A judge
/// that has stopped reading takes nothing more; the copy still does.
struct Said {
    judge: std::io::PipeWriter,
    echo: Box<dyn Write + Send>,
    lines: Arc<AtomicUsize>,
}

impl Write for Said {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let lines = b.iter().filter(|&&c| c == b'\n').count();
        self.lines.fetch_add(lines, Ordering::Relaxed);
        self.echo.write_all(b)?;
        let _ = self.judge.write_all(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        let _ = self.judge.flush();
        self.echo.flush()
    }
}

/// `solution` against `judge` on the hidden test `hidden`, each side run by `run` (the engine,
/// or the reference interpreter); what the solution prints goes to `echo` too.
pub fn judged(
    solution: &Program,
    judge: &Program,
    hidden: &[u8],
    echo: Box<dyn Write + Send>,
    run: &(dyn Fn(&Program, RunInput) -> Outcome + Sync),
) -> std::io::Result<Ruling> {
    let (asked, to_solution) = std::io::pipe()?;
    let (told, to_judge) = std::io::pipe()?;
    let lines = Arc::new(AtomicUsize::new(0));
    let said = Said {
        judge: to_judge,
        echo,
        lines: Arc::clone(&lines),
    };
    let judge_in = RunInput {
        io: Io::Judged(hidden.to_vec(), Box::new(told)),
        ..judge.streamed(Box::new(std::io::empty()), Box::new(to_solution))
    };
    let solution_in = solution.streamed(Box::new(asked), Box::new(said));
    let stack = usize::try_from(judge_in.limits.stack).unwrap_or(usize::MAX);
    std::thread::scope(|s| {
        let judging = (std::thread::Builder::new())
            .stack_size(stack)
            .spawn_scoped(s, move || run(judge, judge_in))?;
        let solution = run(solution, solution_in);
        let judge =
            (judging.join()).map_err(|_| std::io::Error::other("the judge's run panicked"))?;
        Ok(Ruling {
            solution,
            judge,
            lines: lines.load(Ordering::Relaxed),
        })
    })
}

/// What `cpl run` says of `r` after the runs' own lines (R06.4.3): that the interactor `name`
/// accepted it, or which side failed with the trap that says why, `shown` writing a trap of the
/// solution (`true`) or of the judge. A side left with nothing to read by the other's failure
/// says nothing more.
pub fn verdict(name: &str, r: &Ruling, shown: impl Fn(&Trap, bool) -> String) -> String {
    let starved = |t: &Trap| t.fault == Fault::NoToken;
    let (s, j) = (&r.solution.trap, &r.judge.trap);
    if s.is_none() && j.is_none() {
        let lines = r.lines;
        return format!(
            "cpl: the interactor `{name}` accepted the run ({lines} lines from the solution)\n"
        );
    }
    let mut out = String::new();
    let first = |t: &Trap, other: &Option<Trap>| !starved(t) || other.as_ref().is_none_or(starved);
    if let Some(t) = s.as_ref().filter(|t| first(t, j)) {
        out += "cpl: the solution failed\n";
        out += &shown(t, true);
    }
    if let Some(t) = j.as_ref().filter(|t| first(t, s)) {
        out += &format!("cpl: the interactor `{name}` rejected the run\n");
        out += &shown(t, false);
    }
    out
}
