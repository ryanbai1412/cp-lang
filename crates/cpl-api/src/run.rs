//! Running a built program (features/run.md): `Snapshot::program` builds, `ProgramApi::run`
//! only runs, on the engine, stepping in slices so a cancel ends it within one and a step limit
//! exactly where it falls.
use cpl_diag::{FileId, Span};
pub use cpl_driver::host::{CaseSpan, RunSpans};
use cpl_driver::host::{Program, RunOptions, Stop};
use cpl_driver::trace::RunEvent;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Steps between two looks at the cancel flag and the step limit.
const SLICE: u64 = 1 << 20;

/// A run built under the snapshot lease. Execution can outlive a later edit.
pub struct PreparedRun {
    program: ProgramApi,
    input: RunInput,
    options: RunOptions,
}

/// Complete events up to the capture budget, independent of the stdout and step limits.
#[derive(Debug, PartialEq, Eq)]
pub struct RunRecording {
    pub truncated: bool,
    pub events: Vec<RunEvent>,
}

impl crate::Snapshot {
    pub fn prepare_run(
        &self,
        root: &FileId,
        input: RunInput,
        record: bool,
    ) -> crate::Answer<Result<PreparedRun, Vec<crate::Diagnostic>>> {
        Ok(self
            .build_program(root, record)?
            .map(|program| PreparedRun {
                program,
                input,
                options: RunOptions {
                    record,
                    ..Default::default()
                },
            }))
    }
}

impl PreparedRun {
    pub(crate) fn stress(program: ProgramApi, input: RunInput, seed: Option<u64>) -> Self {
        Self {
            program,
            input,
            options: RunOptions {
                seed,
                ..Default::default()
            },
        }
    }

    pub fn counted_cases(&self) -> bool {
        self.program.program.counted_cases()
    }

    pub fn run(self, cancel: &Cancel) -> (RunResult, Option<RunRecording>) {
        let (result, recording, _) = self.run_with_cases(cancel, 0);
        (result, recording)
    }

    pub fn run_with_cases(
        self,
        cancel: &Cancel,
        limit: usize,
    ) -> (RunResult, Option<RunRecording>, RunSpans) {
        self.program.execute(
            self.input,
            cancel,
            RunOptions {
                case_limit: limit,
                ..self.options
            },
        )
    }
}

/// A built program, ready to run any number of times.
pub struct ProgramApi {
    pub(crate) entry: crate::dev::Entry,
    pub(crate) program: Arc<Program>,
    pub(crate) root: FileId,
    /// The snapshot it was built from, which builds it again with events for a trap's note.
    pub(crate) snapshot: crate::Snapshot,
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
    /// Whether a reachable body requires the native C++ runner.
    pub fn requires_cpp(&self) -> bool {
        self.program.requires_cpp()
    }

    /// A trap's note on its locals: the program built again with events and run on what the
    /// trapped run read (decision 219), or nothing when that run shows none.
    fn locals_note(
        &self,
        read: Vec<u8>,
        limit: u64,
        cancel: &Cancel,
        stdout: &[u8],
        trap: &cpl_driver::Trap,
    ) -> String {
        let build = crate::dev::Build {
            events: true,
            ..Default::default()
        };
        let key = self.snapshot.key(&self.root, &build);
        let Ok(Ok(p)) = self.snapshot.ask(|db| cpl_driver::host::program(db, &key)) else {
            return String::new();
        };
        let mut go_on = |steps: u64| match cancel.asked() {
            true => 0,
            false => limit.saturating_sub(steps),
        };
        // Origin and instance numbers belong to a build. Compare their
        // resolved sites and diagnostics across the two builds instead.
        let out = Capped::new(stdout.len());
        let ran = p.sliced(
            read,
            Box::new(out.clone()),
            SLICE,
            RunOptions {
                record: true,
                ..Default::default()
            },
            &mut go_on,
        );
        let (Stop::Ended, Some(t)) = (ran.stop, ran.outcome.trap) else {
            return String::new();
        };
        let (bytes, cut) = out.take();
        if ran.events_truncated
            || cut
            || bytes != stdout
            || p.site(&t) != self.program.site(trap)
            || p.said(&t) != self.program.said(trap)
        {
            return String::new();
        }
        cpl_driver::trace::locals_note(&ran.outcome.events).unwrap_or_default()
    }

    /// Runs the program on `input` to its end, a limit or `cancel`.
    pub fn run(&self, input: RunInput, cancel: &Cancel) -> RunResult {
        self.execute(input, cancel, RunOptions::default()).0
    }

    fn execute(
        &self,
        input: RunInput,
        cancel: &Cancel,
        options: RunOptions,
    ) -> (RunResult, Option<RunRecording>, RunSpans) {
        let out = Capped::new(input.limits.output);
        let limit = input.limits.steps;
        let record = options.record;
        let read =
            (!record && options.seed.is_none() && matches!(self.entry, crate::dev::Entry::Program))
                .then(|| input.stdin.clone());
        let mut go_on = |steps: u64| {
            if cancel.asked() {
                0
            } else {
                limit.saturating_sub(steps)
            }
        };
        let mut ran = self.program.sliced(
            input.stdin,
            Box::new(out.clone()),
            SLICE,
            options,
            &mut go_on,
        );
        let (stdout, truncated) = out.take();
        let debug = std::mem::take(&mut ran.outcome.err).into_bytes();
        let (end, stderr) = match (ran.stop, ran.outcome.trap) {
            (Stop::Ended, None) => (RunEnd::Exit(0), Vec::new()),
            (Stop::Ended, Some(t)) => {
                // A recording already ran with events. Never replay it or present
                // locals from a sealed prefix as the state at the trap.
                let mut said = self.program.said(&t);
                if let Some(read) = read {
                    if !truncated {
                        said += &self.locals_note(read, limit, cancel, &stdout, &t);
                    }
                } else if !ran.events_truncated {
                    if let Some(note) = cpl_driver::trace::locals_note(&ran.outcome.events) {
                        said += &note;
                    }
                }
                let stderr = said.into_bytes();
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
        let result = RunResult {
            stdout,
            stderr,
            end,
            steps: ran.steps,
            truncated,
        };
        let recording = record.then(|| RunRecording {
            truncated: ran.events_truncated,
            events: self.program.run_events(ran.outcome.events),
        });
        (result, recording, ran.spans)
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
