//! Contract 7's fast engine: canonical IR compiled to code over registers and flat memory.
//! A value is a run of 64-bit words laid out by its type (`layout`); a frame is a window of
//! one stack of words. Each owner holds a handle to a copy-on-write buffer.
//! Operations mean what `ops` says, so the engine, the reference
//! interpreter and the C++ agree by construction; its output, events and trap are the
//! reference interpreter's, which `tests/programs.rs` checks on every case.
mod compile;
mod exec;
use cpl_ir::layout;
mod peep;
mod verify;

use cpl_ir::ir::Func;
use cpl_ir::prog::{CTy, Program};
use cpl_ir::run::Calls;
pub use cpl_ir::run::{Io, Limits, Outcome, RunInput, Trap};
use cpl_ir::session::{Backend, Session};
pub use exec::{CaseSpan, Run, RunSpans};
use std::sync::Arc;

/// Immutable engine code and the exact functions it was assembled from.
/// Each session still owns its globals, heap, stack, I/O and events.
#[derive(Clone)]
pub struct Prepared {
    code: Arc<compile::Code>,
    funcs: Arc<Vec<Func<CTy>>>,
}

impl Prepared {
    pub fn new(p: &Program, funcs: Arc<Vec<Func<CTy>>>) -> Self {
        Self {
            code: Arc::new(compile::compile(p, &funcs)),
            funcs,
        }
    }

    pub fn engine(&self) -> Engine<'_> {
        Engine {
            code: self.code.clone(),
            funcs: &self.funcs,
        }
    }
}

/// A program compiled for the engine, once: it starts any number of runs (contract 7's
/// `Backend`).
pub struct Engine<'p> {
    code: Arc<compile::Code>,
    funcs: &'p [Func<CTy>],
}

impl<'p> Engine<'p> {
    pub fn new(p: &Program, funcs: &'p [Func<CTy>]) -> Engine<'p> {
        Engine {
            code: Arc::new(compile::compile(p, funcs)),
            funcs,
        }
    }
    /// The stack checks its code makes inside a frame, for the inlined calls that can recur.
    pub fn inlined_checks(&self) -> usize {
        (self.code.blocks.iter().flatten())
            .filter(|op| matches!(op, compile::Op::Fits { .. }))
            .count()
    }
    fn run_of(&self, mut input: RunInput) -> exec::Run<'_> {
        let calls = Calls::new(input.log.take(), self.funcs);
        exec::Run::new(&self.code, self.funcs, Some(input), calls)
    }
    /// A session whose event capture the caller can bound before stepping.
    pub fn session(&self, input: RunInput) -> Box<Run<'_>> {
        Box::new(self.run_of(input))
    }
    /// A fresh run to completion.
    pub fn run(&self, input: RunInput) -> Outcome {
        let mut run = self.session(input);
        run.run();
        run.outcome()
    }
    /// Run a generator with a reproducible, per-case random stream.
    pub fn run_seeded(&self, input: RunInput, seed: u64) -> Outcome {
        let mut run = self.session(input);
        run.seed(seed);
        run.run();
        run.outcome()
    }
    /// A run to its end, then its globals and kept text constants released: what it did, and
    /// how many storage objects are still held, which ownership makes 0.
    pub fn run_held(&self, input: RunInput) -> (Outcome, usize) {
        exec::run_held(self.run_of(input))
    }
}

impl Backend for Engine<'_> {
    fn start(&self, input: RunInput) -> Box<dyn Session + '_> {
        self.session(input)
    }
}

/// One run to its end: `Engine::new(p, funcs).start(input)`, run.
pub fn run(p: &Program, funcs: &[Func<CTy>], input: RunInput) -> Outcome {
    Engine::new(p, funcs).run(input)
}

pub enum Stop {
    Trap(Trap),
    /// It took more steps than it was given.
    Budget,
    /// It reads the input, so its value is decided at run time.
    Input,
}

/// Runs canonical IR with no input for at most `steps` steps, each fn entered and each jump
/// taken back being one: the words each global of `gs` holds when it ends. Compile-time evaluation
/// runs here, so a constant means what running the program would make it.
pub fn eval(
    p: &Program,
    funcs: &[Func<CTy>],
    gs: &[usize],
    steps: u64,
) -> Result<Vec<Vec<u64>>, Stop> {
    let code = compile::compile(p, funcs);
    exec::eval(&code, gs, steps)
}
