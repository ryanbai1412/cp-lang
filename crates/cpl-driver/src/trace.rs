//! `trace(BuildKey, input)` (contract 8, handbook/design/next/events.md): one run of the db's
//! `program(BuildKey)` built with events, as the recording tools read through methods. Each step
//! is an event of the stream and its `At`. Editor runs use the compiled program's spans
//! and frame IDs to avoid building a call path for every event.
use crate::linked::{BuildKey, Built, Linked};
use crate::{Diag, Form, Outcome};
use cpl_db::db::Db;
use cpl_ir::ir::EventKind;
use cpl_ir::run::{at, At, Fired};
use std::sync::Arc;

/// One event in a bounded editor recording. Frame zero is the top level.
#[derive(Debug, PartialEq, Eq)]
pub struct RunEvent {
    pub kind: RunEventKind,
    pub name: String,
    pub func: String,
    pub frame: usize,
    pub depth: usize,
    pub values: Vec<String>,
    pub span: Option<cpl_diag::Span>,
    pub binding: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RunEventKind {
    Enter,
    Exit,
    Write,
    Bind,
}

impl crate::program::Program {
    /// Project the captured prefix in one pass. Unlike trace alignment this only
    /// needs the active frame IDs, never a copy of the call path per event.
    pub fn run_events(&self, events: Vec<Fired>) -> Vec<RunEvent> {
        let mut open = Vec::new();
        let mut next = 0;
        let mut rows = Vec::with_capacity(events.len());
        for e in events {
            let f = &self.0.prog.insts[e.func as usize];
            let func = &f.name;
            let (kind, name, binding) = match e.kind {
                EventKind::Enter => {
                    next += 1;
                    open.push(next);
                    (RunEventKind::Enter, func.clone(), None)
                }
                EventKind::Exit => (RunEventKind::Exit, func.clone(), None),
                EventKind::Write { global, shown } => (
                    RunEventKind::Write,
                    shown.to_string(),
                    Some(format!("g:{global}")),
                ),
                EventKind::Bind { local, shown } => (
                    RunEventKind::Bind,
                    shown.to_string(),
                    Some(format!("l:{}:{local}", e.func)),
                ),
            };
            let exit = kind == RunEventKind::Exit;
            rows.push(RunEvent {
                kind,
                name,
                func: func.clone(),
                values: e.vals,
                binding,
                frame: open.last().copied().unwrap_or(0),
                depth: open.len(),
                span: self.0.site(f.origins[e.site as usize]),
            });
            if exit {
                open.pop();
            }
        }
        rows
    }
}

/// A run's events, each with its `At`, the calls they make up and how the run ended.
pub struct Recording {
    events: Vec<Fired>,
    at: Vec<At>,
    /// Each fn's name, by instance.
    names: Vec<Arc<str>>,
    calls: Vec<Call>,
    outcome: Outcome,
}

/// One event of a run: what it reports, in which fn, the values it shows and how many calls
/// are open around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step<'a> {
    pub kind: &'a EventKind,
    pub func: &'a str,
    pub vals: &'a [String],
    pub depth: usize,
}

/// One call of a fn: the steps it took and what it returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub name: Arc<str>,
    /// 1-based: the third call of `name` in the run is call 3.
    pub ordinal: usize,
    /// The steps taken while it ran are `entry..=exit`; a call the run never returned from
    /// runs to the last step.
    pub entry: usize,
    pub exit: Option<usize>,
    /// Fns running around it; a fn called from the top level is at 1.
    pub depth: usize,
    /// Its shown parameters, in order.
    pub args: Vec<String>,
    /// Its shown result, unless it returns nothing or never returned.
    pub returned: Option<String>,
}

impl Recording {
    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn step(&self, i: usize) -> Option<Step<'_>> {
        let (e, a) = (self.events.get(i)?, &self.at[i]);
        Some(Step {
            kind: &e.kind,
            func: &self.names[e.func as usize],
            vals: &e.vals,
            depth: a.call.len(),
        })
    }

    pub fn calls(&self) -> &[Call] {
        &self.calls
    }

    /// Where step `i` is in the run: its calls, its site and which time the site ran.
    pub fn place(&self, i: usize) -> Option<&At> {
        self.at.get(i)
    }

    pub fn outcome(&self) -> &Outcome {
        &self.outcome
    }
}

/// `job`'s program run on `input`, its events reported, or every diagnostic that stops it.
pub fn trace(db: &Db, job: &BuildKey, input: &str) -> Result<Recording, Arc<[Diag]>> {
    let job = BuildKey {
        events: true,
        ..job.clone()
    };
    let p = match db.get::<Linked>(&job) {
        Ok(Built(built)) => built?,
        Err(e) => return Err(Arc::from(vec![Diag::internal(&e)])),
    };
    let outcome = p.run(input);
    let funcs = p.form(Form::Raw).1;
    let at = at(&outcome.events, funcs);
    let names: Vec<Arc<str>> = funcs.iter().map(|f| Arc::from(f.name.as_str())).collect();
    let calls = calls(&outcome.events, &names);
    Ok(Recording {
        events: outcome.events.clone(),
        at,
        names,
        calls,
        outcome,
    })
}

/// The calls the stream's `Enter`s open and its `Exit`s close.
fn calls(events: &[Fired], names: &[Arc<str>]) -> Vec<Call> {
    let (mut calls, mut open) = (Vec::<Call>::new(), Vec::new());
    let mut seen = vec![0; names.len()];
    for (i, e) in events.iter().enumerate() {
        match e.kind {
            EventKind::Enter => {
                seen[e.func as usize] += 1;
                open.push(calls.len());
                calls.push(Call {
                    name: names[e.func as usize].clone(),
                    ordinal: seen[e.func as usize],
                    entry: i,
                    exit: None,
                    depth: open.len(),
                    args: e.vals.clone(),
                    returned: None,
                });
            }
            EventKind::Exit => {
                if let Some(c) = open.pop() {
                    calls[c].exit = Some(i);
                    calls[c].returned = e.vals.first().cloned();
                }
            }
            EventKind::Write { .. } | EventKind::Bind { .. } => {}
        }
    }
    calls
}

/// A trap's note on the values its innermost call of the user's file holds, from the events of
/// a run with them (decision 219): each named local by its last value, in the order first bound,
/// or at the top level each top-level binding written, on one line (Rtrace.1). `None` when it shows none.
pub fn locals_note(events: &[Fired]) -> Option<String> {
    let mut frames: Vec<Vec<(Arc<str>, String)>> = vec![Vec::new()];
    for e in events {
        let set = |frame: &mut Vec<(Arc<str>, String)>, name: &Arc<str>| {
            let v = e.vals.first().cloned().unwrap_or_default();
            match frame.iter_mut().find(|(n, _)| n == name) {
                Some(at) => at.1 = v,
                None => frame.push((name.clone(), v)),
            }
        };
        match &e.kind {
            EventKind::Enter => frames.push(Vec::new()),
            EventKind::Exit if frames.len() > 1 => drop(frames.pop()),
            EventKind::Exit => {}
            EventKind::Bind { shown, .. } => {
                frames.last_mut().into_iter().for_each(|f| set(f, shown))
            }
            EventKind::Write { shown, .. } => set(&mut frames[0], shown),
        }
    }
    let top = frames.pop().filter(|f| !f.is_empty())?;
    // The note is one line: a value a trace shows on several, such as a table, has its
    // lines joined by ` / `.
    let shown = |(n, v): &(Arc<str>, String)| format!("{n} = {}", v.replace('\n', " / "));
    let shown: Vec<String> = top.iter().map(shown).collect();
    Some(format!("note: locals: {}\n", shown.join(", ")))
}

#[cfg(test)]
mod tests;
