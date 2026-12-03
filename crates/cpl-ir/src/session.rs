//! Contract 7's run control: a program prepared for one backend (`Backend`) starts runs
//! (`Session`) that tools drive the same way on every backend. A session runs to its end, steps,
//! pauses, is cancelled from another thread, saves and restores its state, and calls a fn of
//! its program. A one-shot run is `start(input).run()` then `outcome()`, so a session's run
//! is the run (check `case.session-agree`).
//!
//! A step is a backend's own unit (each fn entered and each jump taken back); step counts are
//! not compared across backends, which run different forms of the program. Events are.
use crate::prog::CTy;
use crate::run::{Outcome, RunInput, Trap, Value};
use std::any::Any;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// A program prepared for one backend: it starts any number of runs, from any thread.
pub trait Backend: Sync {
    fn start(&self, input: RunInput) -> Box<dyn Session + '_>;
}

/// One run of a program. Nothing it does reaches another session.
pub trait Session {
    /// Runs `steps` more steps and pauses as it takes the last, or ends before; `step(0)`
    /// runs nothing.
    fn step(&mut self, steps: u64) -> Ran;
    /// Runs until the program ends or the session is cancelled.
    fn run(&mut self) -> Ran {
        loop {
            match self.step(u64::MAX) {
                Ran::Paused => {}
                ran => return ran,
            }
        }
    }
    /// The steps it has run, calls made with `call` not counted.
    fn steps(&self) -> u64;
    /// Its whole state now: the program's, the output written and the input read. The
    /// output already handed to `RunInput::out` stays handed; the sink gets it again when a
    /// restored run writes it again.
    fn snapshot(&self) -> Checkpoint;
    /// Puts back the state `c` saved, from this session or another one of the same backend.
    fn restore(&mut self, c: &Checkpoint) -> Result<(), Foreign>;
    /// Stops whichever `step`, `run` or `call` is running, or the next one, from any thread.
    fn cancel(&self) -> Cancel;
    /// Calls fn `f` with `args` where the run is, on the globals as they are, to its end; the
    /// output it writes joins the run's, and its writes to globals stay.
    fn call(&mut self, f: usize, args: &[Value]) -> Result<Value, Called>;
    /// What the run did: its output, its events, and its trap if it ended in one.
    fn outcome(self: Box<Self>) -> Outcome;
}

/// How a `step` or `run` ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// The program ended, trapped or not: `outcome` says how.
    Ended,
    /// It ran the steps it was given; the next `step` goes on from here.
    Paused,
    /// `Cancel::cancel` stopped it between two steps; the next `step` goes on from here.
    Cancelled,
    /// The backend cannot go on in a run as deep as this one (the reference interpreter's
    /// host-stack cap, `Limits::oracle_depth`): there is no run to compare.
    TooDeep,
}

/// How a `call` stopped short of its value.
#[derive(Debug)]
pub enum Called {
    Trap(Trap),
    Cancelled,
    TooDeep,
    /// `f` is no fn of the program, `args` do not fit its parameters, or the run ended
    /// trapped and has no state to call in.
    Refused(&'static str),
}

/// A session's saved state, opaque outside its backend, and the prepared program it is of.
pub struct Checkpoint {
    of: Prepared,
    state: Box<dyn Any + Send>,
}

impl Checkpoint {
    pub fn new(of: Prepared, state: impl Any + Send) -> Checkpoint {
        Checkpoint {
            of,
            state: Box::new(state),
        }
    }
    /// The state saved, when the checkpoint is of `of`.
    pub fn of<T: Any>(&self, of: Prepared) -> Result<&T, Foreign> {
        (self.of == of)
            .then(|| self.state.downcast_ref())
            .flatten()
            .ok_or(Foreign)
    }
}

/// One prepared program of one backend, unlike every other in the process: a checkpoint is
/// restored only into a session it started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prepared(u64);

impl Prepared {
    pub fn fresh() -> Prepared {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Prepared(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for Prepared {
    fn default() -> Prepared {
        Prepared::fresh()
    }
}

/// A checkpoint of another prepared program.
#[derive(Debug, PartialEq, Eq)]
pub struct Foreign;

/// A handle that cancels its session from any thread. A cancel stops one `step`, `run` or
/// `call`: the next one runs.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    /// Whether a cancel is waiting.
    pub fn waiting(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    /// Whether a cancel is waiting, which this takes.
    pub fn take(&self) -> bool {
        self.0.load(Ordering::Relaxed) && self.0.swap(false, Ordering::Relaxed)
    }
}

/// Whether a value of type `t` may cross a run's edge as a `Value`: data, no reference, fn or
/// view into a run, and no range, whose words each backend keeps its own way.
pub fn data(t: &CTy) -> bool {
    !matches!(
        t,
        CTy::Ref(_) | CTy::Fn(..) | CTy::Clo(_) | CTy::Lent(_) | CTy::Range(..) | CTy::RangeTo(..)
    )
}
