//! Running a built program (features/run.md): `Snapshot::program` builds, `ProgramApi::run`
//! only runs, on the engine, stepping in slices so a cancel ends it within one and a step limit
//! exactly where it falls.
use cpl_diag::{FileId, Span};
use cpl_driver::host::{Program, Stop};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Steps between two looks at the cancel flag and the step limit.
const SLICE: u64 = 1 << 20;

/// A built program, ready to run any number of times.
pub struct ProgramApi {
    pub(crate) program: Arc<Program>,
    pub(crate) root: FileId,
}

/// What a run is given.
#[derive(Clone, Debug, Default)]
pub struct RunInput {
    pub stdin: Vec<u8>,
    pub limits: Limits,
}

/// What a run may use beyond the judge's memory and stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Engine steps: the run ends as `Limit(Steps)` when it has taken this many.
    pub steps: u64,
    /// Bytes of stdout kept; the rest is cut and `truncated` set, and the run goes on.
    pub output: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            steps: 1_000_000_000,
            output: 1 << 20,
        }
    }
}

/// Stops a run from any thread: the run ends as `Cancelled` within one slice.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn asked(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunResult {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub end: RunEnd,
    pub steps: u64,
    /// Whether stdout went past `Limits::output` and was cut.
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunEnd {
    Exit(i32),
    /// A failed check or fault: its code in the diagnostic registry, its message, and the span
    /// of the user's file it names.
    Trap {
        code: &'static str,
        message: String,
        at: Option<(FileId, Span)>,
    },
    Limit(LimitKind),
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitKind {
    Steps,
    /// Deeper than the engine can go.
    Depth,
}

impl ProgramApi {
    /// The C++ the judge builds: what a contestant submits (features/run.md).
    pub fn cpp(&self) -> String {
        self.program.cpp()
    }

    /// Runs the program on `input` to its end, a limit or `cancel`.
    pub fn run(&self, input: RunInput, cancel: &Cancel) -> RunResult {
        let out = Capped::new(input.limits.output);
        let limit = input.limits.steps;
        let mut go_on = |steps: u64| {
            if cancel.asked() {
                0
            } else {
                limit.saturating_sub(steps)
            }
        };
        let mut ran = (self.program).sliced(input.stdin, Box::new(out.clone()), SLICE, &mut go_on);
        let (stdout, truncated) = out.take();
        let debug = std::mem::take(&mut ran.outcome.err).into_bytes();
        let (end, stderr) = match (ran.stop, ran.outcome.trap) {
            (Stop::Ended, None) => (RunEnd::Exit(0), Vec::new()),
            (Stop::Ended, Some(t)) => {
                let stderr = self.program.said(&t).into_bytes();
                let at = self.program.site(&t).map(|s| (self.root.clone(), s));
                (
                    RunEnd::Trap {
                        code: t.code(),
                        message: t.msg,
                        at,
                    },
                    stderr,
                )
            }
            (Stop::Asked, _) if cancel.asked() => (RunEnd::Cancelled, Vec::new()),
            (Stop::Asked, _) => (RunEnd::Limit(LimitKind::Steps), Vec::new()),
            (Stop::TooDeep, _) => (RunEnd::Limit(LimitKind::Depth), Vec::new()),
        };
        let stderr = [debug, stderr].concat();
        RunResult {
            stdout,
            stderr,
            end,
            steps: ran.steps,
            truncated,
        }
    }
}

/// Output kept up to a cap; what is past it is counted as cut, never stored.
#[derive(Clone)]
struct Capped(Arc<Mutex<(Vec<u8>, usize, bool)>>);

impl Capped {
    fn new(cap: usize) -> Capped {
        Capped(Arc::new(Mutex::new((Vec::new(), cap, false))))
    }

    fn take(&self) -> (Vec<u8>, bool) {
        let mut held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        (std::mem::take(&mut held.0), held.2)
    }
}

impl Write for Capped {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let mut held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (kept, cap, cut) = &mut *held;
        let room = cap.saturating_sub(kept.len());
        kept.extend_from_slice(&bytes[..room.min(bytes.len())]);
        *cut |= bytes.len() > room;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
