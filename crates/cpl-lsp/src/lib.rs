//! The language server's protocol core (plan/next/design/editor/lsp.md): a state machine with
//! no IO. A transport calls [`Server::handle`] per message and [`Server::tick`] until
//! [`Server::idle`]; every fact comes from `cpl-api`, and this crate only maps it.
mod doc;
pub mod messages;
mod publish;
mod run;
mod structure;
mod task;
mod uri;
pub use cpl_api::ANALYSIS_STACK;
pub use task::{Done, Step, Task};

use cpl_api::{Cancel, Cancelled, Change, Workspace};
use cpl_json::{obj, Value};
use doc::{Doc, Encoding};
use run::Running;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// LSP error codes the server replies with.
const NOT_INITIALIZED: i64 = -32002;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;
const REQUEST_CANCELLED: i64 = -32800;
const CONTENT_MODIFIED: i64 = -32801;
const REQUEST_FAILED: i64 = -32803;
/// What a request answers when a newer edit took its worth away.
const STALE: (i64, &str) = (CONTENT_MODIFIED, "a newer edit cancelled this request");

/// Deferred work, taken in queue order by `step` (lsp.md 5).
enum Job {
    /// Hands the workspace the document changes made since the job before it, as one revision.
    Apply(Vec<Change>),
    /// Publishes one open document's diagnostics at the revision the last `Apply` made.
    Diagnose(String),
    /// Answers request `id` on `doc` as it was when the request came, the text its positions
    /// were read against: the revision of the last `Apply` before it in the queue.
    Answer {
        id: Value,
        uri: String,
        doc: Doc,
        ask: structure::Ask,
    },
    /// Answers request `id`'s `cpl/run` or `cpl/build` of `doc` as it was when the request came.
    Run {
        id: Value,
        uri: String,
        doc: Doc,
        want: run::Want,
    },
}

impl Job {
    /// Whether an edit takes the job's worth away (lsp.md 5): its answer is about the whole
    /// document as it was, diagnostics, semantic tokens, edits to apply, or a program to run,
    /// so a queued one goes when an edit comes, its request answered `ContentModified`. The
    /// rest answer at their revision, which the client maps through its own edits.
    fn superseded_by_edit(&self) -> bool {
        match self {
            Job::Apply(_) => false,
            Job::Diagnose(_) | Job::Run { .. } => true,
            Job::Answer { ask, .. } => ask.superseded_by_edit(),
        }
    }

    fn id(&self) -> Option<&Value> {
        match self {
            Job::Apply(_) | Job::Diagnose(_) => None,
            Job::Answer { id, .. } | Job::Run { id, .. } => Some(id),
        }
    }
}

/// A job's method and the document version it is for (`Server::next`, `Task::work`).
#[derive(Debug, Clone, PartialEq)]
pub struct Work {
    pub method: &'static str,
    pub uri: String,
    pub version: i32,
    /// The request the work answers, which a panic must still answer.
    pub id: Option<Value>,
}

/// A task taken and not yet finished.
struct Taken {
    /// Whether an edit applied while it runs makes its answer `ContentModified`.
    superseded_by_edit: bool,
    /// Whether it reads the database, so an `Apply` it does not yield to waits for it.
    holds_apply: bool,
    /// `Server::edits` when it was taken.
    edits: u64,
    work: Option<Work>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Fresh,
    Running,
    ShutDown,
}

pub struct Server {
    ws: Workspace,
    docs: BTreeMap<String, Doc>,
    queue: VecDeque<Job>,
    enc: Encoding,
    /// Whether the client takes versioned `documentChanges` in a workspace edit.
    versioned: bool,
    state: State,
    /// How many edits have come, so a task finishing after one knows.
    edits: u64,
    /// The tasks taken and not yet finished, by key.
    taken: BTreeMap<u64, Taken>,
    next_key: u64,
    /// Whether `cpl/run` is served (`allow_runs`); a language worker never runs programs.
    runs: bool,
    /// The last diagnostics published per URI, so an unchanged list is not sent again.
    published: BTreeMap<String, Value>,
    /// The document versions the compiler panicked on, whose jobs are answered without it
    /// (`cpl/skip`, web.md 4).
    skipped: BTreeSet<(String, i32)>,
    /// The URI std's module files are under: `file:///` in the browser, so `std.graph` is
    /// `file:///std/graph.cp` (lsp.md 3). Native clients with a matching source tree can supply its
    /// parent URI through initializationOptions.stdSourceRoot.
    std_root: Option<String>,
    exit: Option<i32>,
}

impl Default for Server {
    fn default() -> Server {
        Server {
            std_root: Some("file:///".into()),
            ..Server::new(Workspace::closed())
        }
    }
}

impl Server {
    pub fn new(ws: Workspace) -> Server {
        Server {
            ws,
            docs: BTreeMap::new(),
            queue: VecDeque::new(),
            enc: Encoding::Utf16,
            versioned: false,
            state: State::Fresh,
            edits: 0,
            taken: BTreeMap::new(),
            next_key: 0,
            runs: false,
            published: BTreeMap::new(),
            skipped: BTreeSet::new(),
            std_root: None,
            exit: None,
        }
    }

    /// Serves `cpl/run` and `cpl/build` (lsp.md 9): the native host and the browser's run worker do; the
    /// browser's language worker does not, so no run holds back its diagnostics.
    pub fn allow_runs(&mut self) {
        self.runs = true;
    }

    /// The process exit code once `exit` arrived: 0 after `shutdown`, else 1.
    pub fn exit_code(&self) -> Option<i32> {
        self.exit
    }

    /// Takes one message: updates documents, queues work and answers what needs no checking.
    pub fn handle(&mut self, msg: &Value) -> Vec<Value> {
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            return Vec::new();
        };
        let params = msg.get("params").cloned().unwrap_or_default();
        match msg.get("id") {
            Some(id) => self
                .request(id.clone(), method, &params)
                .into_iter()
                .collect(),
            None => self.notify(method, &params),
        }
    }

    /// The reply to a request, or none yet when a queued job will send it.
    fn request(&mut self, id: Value, method: &str, params: &Value) -> Option<Value> {
        let answer = match (self.state, method) {
            (State::Fresh, "initialize") => {
                self.state = State::Running;
                Ok(self.initialize(params))
            }
            (State::Fresh, _) => Err((NOT_INITIALIZED, "the server is not initialized")),
            (State::ShutDown, _) => Err((INVALID_REQUEST, "the server is shut down")),
            (State::Running, "shutdown") => {
                self.state = State::ShutDown;
                Ok(Value::Null)
            }
            (State::Running, "initialize") => Err((INVALID_REQUEST, "initialized already")),
            (State::Running, "cpl/run" | "cpl/build") if !self.runs => Err((
                METHOD_NOT_FOUND,
                "this server runs no programs; the run worker does",
            )),
            (State::Running, m @ ("cpl/run" | "cpl/build")) => {
                let uri = params.at(&["textDocument", "uri"]).as_str();
                match uri.and_then(|u| self.docs.get(u).map(|d| (u, d))) {
                    Some((uri, doc)) => {
                        let (uri, doc, want) =
                            (uri.to_string(), doc.clone(), run::Want::of(m, params));
                        let job = Job::Run { id, uri, doc, want };
                        self.queue.push_back(job);
                        return None;
                    }
                    None => Err((INVALID_PARAMS, "the document is not open")),
                }
            }
            (State::Running, m) if structure::Ask::named(m) => {
                let uri = params.at(&["textDocument", "uri"]).as_str();
                match uri.and_then(|u| self.docs.get(u).map(|d| (u, d))) {
                    Some((uri, d)) => match structure::Ask::of(m, params, d, self.enc) {
                        Some(ask) => {
                            let (uri, doc) = (uri.to_string(), d.clone());
                            let job = Job::Answer { id, uri, doc, ask };
                            self.queue.push_back(job);
                            return None;
                        }
                        None => Err((INVALID_PARAMS, "the range is outside the document")),
                    },
                    None => Err((INVALID_PARAMS, "the document is not open")),
                }
            }
            (State::Running, _) => Err((METHOD_NOT_FOUND, "no such method")),
        };
        Some(reply(id, answer))
    }

    fn initialize(&mut self, params: &Value) -> Value {
        if let Some(root) = params
            .at(&["initializationOptions", "stdSourceRoot"])
            .as_str()
        {
            if root.starts_with("file:///") && root.ends_with('/') {
                self.std_root = Some(root.to_string());
            }
        }
        let offered = params.at(&["capabilities", "general", "positionEncodings"]);
        let utf8 =
            (offered.as_array().unwrap_or_default().iter()).any(|e| e.as_str() == Some("utf-8"));
        let changes = [
            "capabilities",
            "workspace",
            "workspaceEdit",
            "documentChanges",
        ];
        self.versioned = params.at(&changes).as_bool() == Some(true);
        self.enc = if utf8 {
            Encoding::Utf8
        } else {
            Encoding::Utf16
        };
        let capabilities = obj([
            ("positionEncoding", self.enc.name().into()),
            (
                "textDocumentSync",
                obj([("openClose", true.into()), ("change", Value::Int(2))]),
            ),
            ("hoverProvider", true.into()),
            (
                "completionProvider",
                obj([
                    ("triggerCharacters", Value::Array(vec![".".into()])),
                    ("resolveProvider", false.into()),
                ]),
            ),
            (
                "signatureHelpProvider",
                obj([
                    (
                        "triggerCharacters",
                        Value::Array(vec!["(".into(), ",".into()]),
                    ),
                    ("retriggerCharacters", Value::Array(vec![")".into()])),
                ]),
            ),
            ("definitionProvider", true.into()),
            ("referencesProvider", true.into()),
            ("documentHighlightProvider", true.into()),
            ("renameProvider", obj([("prepareProvider", true.into())])),
            ("documentFormattingProvider", true.into()),
            ("documentSymbolProvider", true.into()),
            ("foldingRangeProvider", true.into()),
            ("inlayHintProvider", true.into()),
            (
                "semanticTokensProvider",
                obj([
                    (
                        "legend",
                        obj([
                            ("tokenTypes", strings(&structure::TOKEN_TYPES)),
                            ("tokenModifiers", strings(&structure::TOKEN_MODIFIERS)),
                        ]),
                    ),
                    ("full", true.into()),
                    ("range", false.into()),
                ]),
            ),
            (
                "codeActionProvider",
                obj([("codeActionKinds", Value::Array(vec!["quickfix".into()]))]),
            ),
        ]);
        obj([
            ("capabilities", capabilities),
            (
                "serverInfo",
                obj([
                    ("name", "cpl".into()),
                    ("version", cpl_build_id::VERSION.into()),
                ]),
            ),
        ])
    }

    fn notify(&mut self, method: &str, params: &Value) -> Vec<Value> {
        if method == "exit" {
            self.exit = Some(if self.state == State::ShutDown { 0 } else { 1 });
            return Vec::new();
        }
        if self.state != State::Running {
            return Vec::new();
        }
        if method == "$/cancelRequest" || method == "cpl/cancelRun" {
            return params.get("id").map_or_else(Vec::new, |id| self.cancel(id));
        }
        let doc = params.get("textDocument");
        let uri = doc.and_then(|d| d.get("uri")).and_then(Value::as_str);
        let Some(uri) = uri.map(str::to_string) else {
            return Vec::new();
        };
        let version = doc.and_then(|d| d.get("version")).and_then(Value::as_i64);
        let version = version.and_then(|v| i32::try_from(v).ok());
        match method {
            "textDocument/didOpen" => {
                let text = doc.and_then(|d| d.get("text")).and_then(Value::as_str);
                let Some(version) = version else {
                    return vec![log(
                        1,
                        &format!("{uri}: didOpen has no version; not opened"),
                    )];
                };
                let doc = Doc::new(uri::file_of(&uri), version, text.unwrap_or("").into());
                self.docs.insert(uri.clone(), doc);
                self.changed(uri)
            }
            "textDocument/didChange" => {
                let Some(d) = self.docs.get_mut(&uri) else {
                    return Vec::new();
                };
                let Some(version) = version else {
                    return self.drop_doc(&uri, "a change has no version");
                };
                let mut out = Vec::new();
                if version <= d.version {
                    let was = d.version;
                    let why = format!("{uri}: version {version} follows {was}; applied anyway");
                    out.push(log(2, &why));
                }
                let changes = params.get("contentChanges").and_then(Value::as_array);
                let applied =
                    (changes.unwrap_or_default().iter()).try_for_each(|c| d.change(c, self.enc));
                d.version = version;
                if applied.is_err() {
                    return self.drop_doc(&uri, "a change's range lies outside the document");
                }
                out.extend(self.changed(uri));
                out
            }
            "textDocument/didClose" => {
                let mut out = self.close(&uri);
                out.push(publish::clear(&uri));
                out
            }
            "cpl/skip" => {
                let Some(version) = version else {
                    return Vec::new();
                };
                // The skipped version publishes why it has no diagnostics.
                self.skipped.insert((uri.clone(), version));
                if !self
                    .queue
                    .iter()
                    .any(|j| matches!(j, Job::Diagnose(u) if *u == uri))
                {
                    self.queue.push_back(Job::Diagnose(uri));
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// A `$/cancelRequest` (lsp.md 5): a queued request goes, answered `RequestCancelled`; one
    /// already running, or answered, is answered as it would have been.
    fn cancel(&mut self, id: &Value) -> Vec<Value> {
        let at = self.queue.iter().position(|j| j.id() == Some(id));
        match at.and_then(|at| self.queue.remove(at)) {
            Some(_) => vec![reply(
                id.clone(),
                Err((REQUEST_CANCELLED, "the request was cancelled")),
            )],
            None => Vec::new(),
        }
    }

    /// Queues an `Apply` of `uri`'s new text.
    fn changed(&mut self, uri: String) -> Vec<Value> {
        let Some(d) = self.docs.get(&uri) else {
            return Vec::new();
        };
        let (file, text, version) = (d.file.clone(), d.text.clone(), d.version);
        (self.skipped).retain(|(u, v)| *u != uri || *v == version);
        self.queue_apply(Change::SetText { file, text })
    }

    fn close(&mut self, uri: &str) -> Vec<Value> {
        self.skipped.retain(|(u, _)| u != uri);
        let Some(d) = self.docs.remove(uri) else {
            return Vec::new();
        };
        self.published.remove(uri);
        self.queue_apply(Change::Remove { file: d.file })
    }

    /// Queues `change` (lsp.md 5), joining an `Apply` at the back of the queue. The queued jobs
    /// an edit supersedes go, a request among them answered `ContentModified`; a running one
    /// is cancelled when the edit applies, or answers so when it finishes (`finish`).
    fn queue_apply(&mut self, change: Change) -> Vec<Value> {
        self.edits += 1;
        let mut stale = Vec::new();
        self.queue.retain(|j| {
            if !j.superseded_by_edit() {
                return true;
            }
            stale.extend(j.id().map(|id| reply(id.clone(), Err(STALE))));
            false
        });
        match self.queue.back_mut() {
            Some(Job::Apply(changes)) => changes.push(change),
            _ => self.queue.push_back(Job::Apply(vec![change])),
        }
        stale
    }

    /// Drops a document an edit could not be applied to; its next `didOpen` restores it.
    fn drop_doc(&mut self, uri: &str, why: &str) -> Vec<Value> {
        let mut out = self.close(uri);
        let message = format!("{uri}: {why}; reopen the document");
        out.extend([publish::clear(uri), log(1, &message)]);
        out
    }

    /// Runs one queued job on this thread: `step`, then the task it takes, then `finish`.
    pub fn tick(&mut self) -> Vec<Value> {
        match self.step() {
            Step::Task(task) => self.finish(task.run(&Cancel::default())),
            Step::Idle | Step::Wait | Step::Applied => Vec::new(),
        }
    }

    /// Takes the next job: applies an edit here, once no task it must wait for runs, or hands
    /// out the task for any other, for a host to run on any thread and give to `finish`.
    pub fn step(&mut self) -> Step {
        let Some(job) = self.queue.front() else {
            return Step::Idle;
        };
        if matches!(job, Job::Apply(_)) && self.taken.values().any(|t| t.holds_apply) {
            return Step::Wait;
        }
        let work = self.next();
        let superseded_by_edit = job.superseded_by_edit();
        let kind = match self.queue.pop_front() {
            None => return Step::Idle,
            Some(Job::Apply(changes)) => {
                // Waits for the tasks an edit supersedes to unwind (`Db::write`).
                self.ws.apply(changes);
                let open = self.docs.keys().cloned().map(Job::Diagnose);
                self.queue.extend(open);
                return Step::Applied;
            }
            Some(Job::Answer { id, uri, doc, ask }) => task::Kind::Answer {
                id,
                ask,
                snapshot: self.ws.snapshot(),
                at: task::Owned {
                    uri,
                    doc,
                    enc: self.enc,
                    versioned: self.versioned,
                    docs: self.docs.clone(),
                    std_root: self.std_root.clone(),
                },
            },
            Some(Job::Run { id, uri, doc, want }) => {
                task::Kind::Run(self.start(id, uri, doc, want))
            }
            Some(Job::Diagnose(uri)) => match self.docs.get(&uri) {
                None => task::Kind::Ready(task::Outcome::Cancelled(None)),
                Some(d) if self.skipped.contains(&(uri.clone(), d.version)) => {
                    task::Kind::Ready(task::Outcome::Publish {
                        list: publish::stopped(d, self.enc),
                        version: d.version,
                        uri,
                    })
                }
                Some(d) => task::Kind::Diagnose {
                    doc: d.clone(),
                    uri,
                    enc: self.enc,
                    snapshot: self.ws.snapshot(),
                },
            },
        };
        let holds_apply = !superseded_by_edit && matches!(kind, task::Kind::Answer { .. });
        // A started run is the program as it was asked for; an edit leaves it running.
        let superseded_by_edit = superseded_by_edit && !matches!(kind, task::Kind::Run(_));
        let key = self.next_key;
        self.next_key += 1;
        let taken = Taken {
            superseded_by_edit,
            holds_apply,
            edits: self.edits,
            work: work.clone(),
        };
        self.taken.insert(key, taken);
        Step::Task(Box::new(Task { key, work, kind }))
    }

    /// The messages a finished task sends: none for a task an edit superseded, or a request's
    /// `ContentModified`; a document's diagnostics only if it is still at that version and they
    /// changed since the last published.
    pub fn finish(&mut self, done: Done) -> Vec<Value> {
        let Some(taken) = self.taken.remove(&done.key) else {
            return Vec::new();
        };
        let stale = taken.superseded_by_edit && taken.edits != self.edits;
        match done.outcome {
            task::Outcome::Publish { uri, version, list } => {
                let current = self.docs.get(&uri).map(|d| d.version);
                if stale || current != Some(version) || self.published.get(&uri) == Some(&list) {
                    return Vec::new();
                }
                self.published.insert(uri.clone(), list.clone());
                vec![publish::message(&uri, Some(version), list)]
            }
            outcome => outcome.reply(stale).into_iter().collect(),
        }
    }

    /// Forgets task `key`, which panicked, and says what it was working on.
    pub fn abandon(&mut self, key: u64) -> Option<Work> {
        self.taken.remove(&key).and_then(|t| t.work)
    }

    /// Builds a `cpl/run` or `cpl/build` of `doc` at the revision it was asked at, ready to run
    /// anywhere.
    fn start(&self, id: Value, uri: String, doc: Doc, want: run::Want) -> Running {
        let stop = |e: (i64, &'static str)| Err(reply(id.clone(), Err(e)));
        let work = if self.skipped.contains(&(uri.clone(), doc.version)) {
            stop((
                INTERNAL_ERROR,
                "the compiler stopped on this version of the document",
            ))
        } else {
            let snapshot = self.ws.snapshot();
            match want {
                run::Want::Run {
                    input,
                    record,
                    cases,
                    stress,
                } => match run::build(&snapshot, &uri, &doc, self.enc, input, record, stress) {
                    Ok(Ok(program)) => Ok((program, doc, self.enc, cases)),
                    Ok(Err(result)) => Err(reply(id.clone(), Ok(result))),
                    Err(Cancelled) => stop(STALE),
                },
                run::Want::Build => match cpl_api::judge_of(&doc.text) {
                    Err(e) => Err(reply(id.clone(), Err((INVALID_PARAMS, &e)))),
                    Ok(judge) => match run::emit(&snapshot, &judge, &uri, &doc, self.enc) {
                        Ok(result) => Err(reply(id.clone(), Ok(result))),
                        Err(Cancelled) => stop(STALE),
                    },
                },
            }
        };
        Running::new(id, uri, work)
    }

    /// What the next job works on, for a host that must name it if the compiler panics
    /// (`cpl/skip`, web.md 4); none for work on no one document.
    pub fn next(&self) -> Option<Work> {
        let (method, uri, id, version) = match self.queue.front()? {
            Job::Apply(_) => return None,
            Job::Diagnose(uri) => {
                let version = self.docs.get(uri)?.version;
                ("textDocument/publishDiagnostics", uri, None, version)
            }
            Job::Run { uri, id, doc, want } => (want.method(), uri, Some(id), doc.version),
            Job::Answer { uri, ask, id, doc } => (ask.method(), uri, Some(id), doc.version),
        };
        Some(Work {
            method,
            uri: uri.clone(),
            version,
            id: id.cloned(),
        })
    }

    /// Whether nothing is queued; tasks taken may still be running.
    pub fn idle(&self) -> bool {
        self.queue.is_empty()
    }
}

/// A request's reply: its result, or an error with an LSP code.
pub(crate) fn reply(id: Value, answer: Result<Value, (i64, &str)>) -> Value {
    match answer {
        Ok(result) => obj([("jsonrpc", "2.0".into()), ("id", id), ("result", result)]),
        Err((code, message)) => obj([
            ("jsonrpc", "2.0".into()),
            ("id", id),
            (
                "error",
                obj([("code", Value::Int(code)), ("message", message.into())]),
            ),
        ]),
    }
}

/// A `window/logMessage` of `kind` (1 error, 2 warning).
fn log(kind: i64, message: &str) -> Value {
    obj([
        ("jsonrpc", "2.0".into()),
        ("method", "window/logMessage".into()),
        (
            "params",
            obj([("type", Value::Int(kind)), ("message", message.into())]),
        ),
    ])
}

#[cfg(test)]
mod tests;

fn strings(words: &[&str]) -> Value {
    Value::Array(words.iter().map(|w| (*w).into()).collect())
}
