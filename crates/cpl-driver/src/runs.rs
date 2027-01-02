//! Running a built program for a tool: stepped in slices so it can be stopped between two
//! (editor features/run.md, the API's `ProgramApi::run`), and its traps told by line and span.
use crate::Compiled;
use cpl_ir::run::{Io, Outcome, RunInput, Trap};
use cpl_ir::session::{Ran, Session};

/// Optional instrumentation and random stream for a fresh execution.
#[derive(Default)]
pub struct RunOptions {
    pub record: bool,
    pub case_limit: usize,
    pub seed: Option<u64>,
}

/// What a [`crate::program::Program::sliced`] run did and why it stopped.
pub struct Sliced {
    pub spans: cpl_engine::RunSpans,
    pub outcome: Outcome,
    pub events_truncated: bool,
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
    /// The engine, which starts runs of the program as sessions (contract 7).
    pub fn engine(&self) -> cpl_engine::Engine<'_> {
        self.prepared
            .get_or_init(|| cpl_engine::Prepared::new(&self.prog, self.opt.clone()))
            .engine()
    }

    /// Runs `input` on the engine, on the calling thread.
    pub fn run_on(&self, input: RunInput) -> Outcome {
        let log = input.log.clone();
        self.trapped(log, self.engine().run(input))
    }

    /// The line of the user's file origin `o` is on; 0 for none.
    pub fn line(&self, o: u32) -> u32 {
        (o as usize).checked_sub(1).map_or(0, |i| self.lines[i])
    }

    /// Whether origin `o` is in a library.
    fn in_library(&self, o: u32) -> bool {
        (o as usize)
            .checked_sub(1)
            .is_some_and(|i| self.libs[i].is_some())
    }

    /// The origin of the user's file trap `t` names: where it ran, or the user's site that
    /// reached the library code it ran (R09.4.5).
    pub fn placed(&self, t: &Trap) -> u32 {
        let mut ran = std::iter::once(t.origin).chain(t.calls.iter().map(|c| c.1));
        ran.find(|&o| !self.in_library(o)).unwrap_or(0)
    }

    /// What a trap writes to stderr: its code, line and message, the library line it ran, then
    /// its call stack, each call at the user's site running in it.
    pub fn said(&self, t: &Trap) -> String {
        let line = self.line(self.placed(t));
        let mut s = format!("trap: {}: line {line}: {}\n", t.code(), t.msg);
        if let Some(note) = self.library_note(t) {
            s += &note;
        }
        let mut outside = 0;
        let mut calls: Vec<(usize, u32)> = (t.calls.iter().rev())
            .map(|&(f, o)| {
                if !self.in_library(o) {
                    outside = o;
                }
                (f, outside)
            })
            .collect();
        calls.reverse();
        let stack = cpl_ir::run::call_stack(&self.prog.insts, calls, |o| self.line(o));
        if stack.len() > 1 {
            s += &format!("call stack: {}\n", stack.join(" <- "));
        }
        s
    }

    /// `note: kit/m.cp:8: inside `sized``: the library line trap `t` ran and the fn it is in,
    /// the outermost of the innermost calls running it (std's fns it called keep its origin).
    fn library_note(&self, t: &Trap) -> Option<String> {
        let (file, line) = self
            .libs
            .get((t.origin as usize).checked_sub(1)?)?
            .as_ref()?;
        let f = (t.calls.iter()).take_while(|c| c.1 == t.origin).last()?.0;
        let shown = &self.prog.insts.get(f)?.shown;
        Some(format!("note: {file}:{line}: inside `{shown}`\n"))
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
        options: RunOptions,
        go_on: &mut dyn FnMut(u64) -> u64,
    ) -> Sliced {
        let engine = self.engine();
        let input = RunInput {
            io: Io::Fixed(stdin),
            limits: self.limits,
            out: Some(out),
            log: None,
        };
        let mut run = engine.session(input);
        let RunOptions {
            record,
            case_limit,
            seed,
        } = options;
        if let Some(seed) = seed {
            run.seed(seed);
        }
        if case_limit > 0 {
            run.track_cases(case_limit);
        }
        if record {
            // Bound both the number of rows in a reply and their variable-size payload.
            run.limit_events(10_000, 1 << 20);
        }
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
            spans: run.take_spans(),
            events_truncated: run.events_truncated(),
            outcome: run.outcome(),
            stop,
            steps,
        }
    }
}
