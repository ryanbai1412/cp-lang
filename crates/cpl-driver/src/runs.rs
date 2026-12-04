//! Running a built program for a tool: stepped in slices so it can be stopped between two
//! (editor features/run.md, the API's `ProgramApi::run`), and its traps told by line and span.
use crate::Compiled;
use cpl_ir::run::{Io, Outcome, RunInput, Trap};
use cpl_ir::session::Ran;

/// What a [`crate::program::Program::sliced`] run did and why it stopped.
pub struct Sliced {
    pub outcome: Outcome,
    pub stop: Stop,
    pub steps: u64,
}

/// Why a sliced run stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The program ended, trapped or not.
    Ended,
    /// `go_on` said to stop.
    Asked,
    /// The run went deeper than the backend can (`Ran::TooDeep`).
    TooDeep,
}

impl Compiled {
    /// The line of the user's file origin `o` is on; 0 for none.
    pub fn line(&self, o: u32) -> u32 {
        (o as usize).checked_sub(1).map_or(0, |i| self.lines[i])
    }

    /// What a trap writes to stderr: its code, line and message, then its call stack.
    pub fn said(&self, t: &Trap) -> String {
        let mut s = format!(
            "trap: {}: line {}: {}\n",
            t.code(),
            self.line(t.origin),
            t.msg
        );
        let stack =
            cpl_ir::run::call_stack(&self.prog.insts, t.calls.iter().copied(), |o| self.line(o));
        if stack.len() > 1 {
            s += &format!("call stack: {}\n", stack.join(" <- "));
        }
        s
    }

    /// The span of the user's file origin `o` covers; none for none.
    pub fn site(&self, o: u32) -> Option<cpl_diag::Span> {
        (o as usize).checked_sub(1).and_then(|i| self.spans[i])
    }

    /// A run of all of `stdin` on the engine in slices of `slice` steps, writing to `out` as it
    /// flushes; before each slice, `go_on` given the steps so far says how many more it may take
    /// (0: stop there).
    pub fn sliced(
        &self,
        stdin: Vec<u8>,
        out: Box<dyn std::io::Write + Send>,
        slice: u64,
        go_on: &mut dyn FnMut(u64) -> u64,
    ) -> Sliced {
        let engine = self.engine();
        let input = RunInput {
            io: Io::Fixed(stdin),
            limits: self.limits,
            out: Some(out),
            log: None,
        };
        let mut run = cpl_ir::session::Backend::start(&engine, input);
        let stop = loop {
            let left = go_on(run.steps());
            if left == 0 {
                break Stop::Asked;
            }
            match run.step(slice.min(left)) {
                Ran::Ended => break Stop::Ended,
                Ran::TooDeep => break Stop::TooDeep,
                Ran::Paused | Ran::Cancelled => {}
            }
        };
        let steps = run.steps();
        Sliced {
            outcome: run.outcome(),
            stop,
            steps,
        }
    }
}
