//! Work taken off the queue (lsp.md 5): a [`Task`] holds everything it needs, a snapshot and the
//! documents as they were when it was asked, so a host may run it on any thread while the server
//! keeps taking messages, and hands its [`Done`] back to [`Server::finish`](crate::Server::finish).
use crate::doc::{Doc, Encoding};
use crate::{reply, run::Running, structure, Work, STALE};
use cpl_api::{Cancel, Snapshot};
use cpl_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What [`Server::step`](crate::Server::step) did.
pub enum Step {
    /// Nothing is queued.
    Idle,
    /// An edit is next, and waits for the running tasks that answer at the revision before it.
    Wait,
    /// An edit became the workspace's new revision.
    Applied,
    /// A task to run, on this thread or any other.
    Task(Box<Task>),
}

/// One job taken off the queue, to run on any thread.
pub struct Task {
    pub(crate) key: u64,
    pub(crate) work: Option<Work>,
    pub(crate) kind: Kind,
}

pub(crate) enum Kind {
    /// Answered when it was taken: the document was not open, or its version was skipped.
    Ready(Outcome),
    Answer {
        id: Value,
        ask: structure::Ask,
        at: Owned,
        snapshot: Snapshot,
    },
    Diagnose {
        uri: String,
        doc: Doc,
        enc: Encoding,
        snapshot: Snapshot,
    },
    Run(Running),
}

/// The `structure::At` a task answers to, owned so it can cross threads.
pub(crate) struct Owned {
    pub(crate) uri: String,
    pub(crate) doc: Doc,
    pub(crate) enc: Encoding,
    pub(crate) versioned: bool,
    pub(crate) docs: BTreeMap<String, Doc>,
    pub(crate) std_root: Option<String>,
}

/// A finished task, for [`Server::finish`](crate::Server::finish).
pub struct Done {
    pub(crate) key: u64,
    pub(crate) outcome: Outcome,
}

pub(crate) enum Outcome {
    Reply(Value, Result<Value, (i64, &'static str)>),
    /// The run's reply, whole.
    Ran(Value),
    Publish {
        uri: String,
        version: i32,
        list: Value,
    },
    /// A newer revision cancelled the work: a request answers `ContentModified`.
    Cancelled(Option<Value>),
}

impl Done {
    /// The key of the task that finished.
    pub fn key(&self) -> u64 {
        self.key
    }
}

impl Task {
    /// The task's key, which [`Server::abandon`](crate::Server::abandon) takes if it panics.
    pub fn key(&self) -> u64 {
        self.key
    }

    /// What the task works on, which a host must name if the compiler panics on it.
    pub fn work(&self) -> Option<&Work> {
        self.work.as_ref()
    }

    /// Whether the task runs a program, which a host may cancel while it runs.
    pub fn runs(&self) -> bool {
        matches!(self.kind, Kind::Run(_))
    }

    /// Runs the task; only a `cpl/run` heeds `cancel`, stopping at its next slice.
    pub fn run(self, cancel: &Cancel) -> Done {
        let outcome = match self.kind {
            Kind::Ready(outcome) => outcome,
            Kind::Run(running) => Outcome::Ran(running.run(cancel)),
            Kind::Answer {
                id,
                ask,
                at,
                snapshot,
            } => match snapshot.file(&at.doc.file) {
                None => Outcome::Reply(id, Ok(Value::Null)),
                // The revision the task was taken at holds the text the request's positions
                // were read against, so this holds unless the queue's order broke.
                Some(file) if !Arc::ptr_eq(file.text(), &at.doc.text) => {
                    Outcome::Reply(id, Err(STALE))
                }
                Some(file) => {
                    let to = structure::At {
                        uri: &at.uri,
                        doc: &at.doc,
                        enc: at.enc,
                        versioned: at.versioned,
                        docs: &at.docs,
                        std_root: at.std_root.as_deref(),
                    };
                    match ask.answer(&file, &to) {
                        Ok(answer) => Outcome::Reply(id, answer),
                        Err(cpl_api::Cancelled) => Outcome::Cancelled(Some(id)),
                    }
                }
            },
            Kind::Diagnose {
                uri,
                doc,
                enc,
                snapshot,
            } => match snapshot.file(&doc.file) {
                Some(file) if Arc::ptr_eq(file.text(), &doc.text) => {
                    match file.diagnostics(cpl_api::Depth::Full) {
                        Ok(diags) => Outcome::Publish {
                            list: crate::publish::diagnostics(&diags, &uri, &doc, enc),
                            uri,
                            version: doc.version,
                        },
                        Err(cpl_api::Cancelled) => Outcome::Cancelled(None),
                    }
                }
                _ => Outcome::Cancelled(None),
            },
        };
        Done {
            key: self.key,
            outcome,
        }
    }
}

impl Outcome {
    /// The outcome's reply, `ContentModified` when an edit since took its worth away.
    pub(crate) fn reply(self, stale: bool) -> Option<Value> {
        match self {
            Outcome::Reply(id, _) | Outcome::Cancelled(Some(id)) if stale => {
                Some(reply(id, Err(STALE)))
            }
            Outcome::Cancelled(Some(id)) => Some(reply(id, Err(STALE))),
            Outcome::Reply(id, answer) => Some(reply(id, answer)),
            Outcome::Ran(reply) => Some(reply),
            Outcome::Publish { .. } | Outcome::Cancelled(None) => None,
        }
    }
}
