//! `cpl lsp` (cli.md 10.3): the language server on stdio. A reader thread parses frames into a
//! channel; the loop hands the server every waiting message, then takes its next step, and blocks
//! only when the server has nothing it can start (lsp.md 5). Each task the server hands out runs
//! on its own thread, up to one per core, so messages keep flowing while it runs: an edit cancels
//! the work it supersedes, and `cpl/cancelRun { id }` stops a started `cpl/run` (an edit does not).
use crate::Exit;
use cpl_api::{Cancel, Workspace};
use cpl_json::{obj, Value};
use cpl_lsp::{Done, Server, Step};
use std::io::{BufRead, Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Sender};
use std::thread;

const PARSE_ERROR: i64 = -32700;
/// The largest frame read; a larger one is skipped unread, so a hostile length allocates nothing.
const MAX_FRAME: u64 = 64 << 20;
const INTERNAL_ERROR: i64 = -32603;

enum Event {
    Message(Value),
    /// A frame whose body is not JSON.
    Malformed(String),
    /// A task finished.
    Done(Done),
    /// Task `key` panicked.
    Panicked(u64),
    /// End of input, or a header that could not be read.
    End,
}

/// A task running on its own thread; a run's request id and `cancel` stop it.
struct Busy {
    key: u64,
    run: Option<(Value, Cancel)>,
}

/// Serves until `exit`: 0 after `shutdown`, else 1; input ending first finishes the work, then 1.
pub fn serve(input: impl BufRead + Send + 'static, out: &mut dyn Write) -> Exit {
    let (tx, rx) = channel();
    let frames = tx.clone();
    thread::spawn(move || read(input, frames));
    let mut server = Server::new(Workspace::disk());
    server.allow_runs();
    let workers = thread::available_parallelism().map_or(2, |n| n.get().max(2));
    let mut busy: Vec<Busy> = Vec::new();
    // Whether the server's last step could start nothing, so only an event can unblock it.
    let mut stuck = false;
    let mut ended = false;
    loop {
        let event = if (stuck || server.idle()) && !(ended && busy.is_empty()) {
            rx.recv().ok()
        } else {
            rx.try_recv().ok()
        };
        if event.is_some() {
            stuck = false;
        }
        let replies = match event {
            Some(Event::Message(msg)) => {
                stop_runs(&msg, &busy);
                let asked = msg.get("method").and(msg.get("id")).cloned();
                let replies = guarded(&mut server, |s| s.handle(&msg), skip_for(&msg), asked);
                if let Err(e) = write(out, &replies) {
                    return e;
                }
                if let Some(code) = server.exit_code() {
                    return if code == 0 { Exit::Ok } else { Exit::Errors };
                }
                continue;
            }
            Some(Event::Malformed(why)) => vec![error(Value::Null, PARSE_ERROR, &why)],
            Some(Event::Done(done)) => {
                busy.retain(|b| b.key != done.key());
                server.finish(done)
            }
            Some(Event::Panicked(key)) => {
                busy.retain(|b| b.key != key);
                let work = server.abandon(key);
                let skip = work.as_ref().map(|w| skip(&w.uri, w.version));
                let asked = work.and_then(|w| w.id);
                recovered(&mut server, skip, asked)
            }
            Some(Event::End) => {
                ended = true;
                Vec::new()
            }
            None if ended && server.idle() && busy.is_empty() => return Exit::Errors,
            None if busy.len() >= workers => {
                stuck = true;
                Vec::new()
            }
            None => {
                let mut step = None;
                let replies = guarded(
                    &mut server,
                    |s| {
                        step = Some(s.step());
                        Vec::new()
                    },
                    None,
                    None,
                );
                match step {
                    Some(Step::Task(task)) => {
                        let (key, cancel, tx) = (task.key(), Cancel::default(), tx.clone());
                        let id = task.work().and_then(|w| w.id.clone());
                        let run = id.filter(|_| task.runs()).map(|id| (id, cancel.clone()));
                        busy.push(Busy { key, run });
                        let analysis = thread::Builder::new().stack_size(cpl_api::ANALYSIS_STACK);
                        let spawned = analysis.spawn(move || {
                            let event = match catch_unwind(AssertUnwindSafe(|| task.run(&cancel))) {
                                Ok(done) => Event::Done(done),
                                Err(_) => Event::Panicked(key),
                            };
                            let _ = tx.send(event);
                        });
                        if spawned.is_err() {
                            return Exit::Internal;
                        }
                    }
                    Some(Step::Applied) => {}
                    Some(Step::Idle | Step::Wait) | None => stuck = true,
                }
                replies
            }
        };
        if let Err(e) = write(out, &replies) {
            return e;
        }
    }
}

/// `f` on the server; if the compiler panics, request `asked` (if `f` was answering one) gets an
/// internal error, so the editor never waits on it, and the server is told to skip the document
/// version it was on (`cpl/skip`, as the wasm host does), so the same version does not panic again.
pub(crate) fn guarded(
    server: &mut Server,
    f: impl FnOnce(&mut Server) -> Vec<Value>,
    skip: Option<Value>,
    asked: Option<Value>,
) -> Vec<Value> {
    match catch_unwind(AssertUnwindSafe(|| f(server))) {
        Ok(replies) => replies,
        Err(_) => recovered(server, skip, asked),
    }
}

/// What the compiler panicking on a message or task sends: request `asked`'s internal error,
/// and whatever skipping the document version (`skip`) publishes.
fn recovered(server: &mut Server, skip: Option<Value>, asked: Option<Value>) -> Vec<Value> {
    let failed =
        asked.map(|id| error(id, INTERNAL_ERROR, "the compiler hit a bug on this request"));
    let skipped = skip.map(|skip| catch_unwind(AssertUnwindSafe(|| server.handle(&skip))));
    failed
        .into_iter()
        .chain(skipped.into_iter().flat_map(Result::unwrap_or_default))
        .collect()
}

fn skip(uri: &str, version: i32) -> Value {
    let doc = obj([("uri", uri.into()), ("version", Value::Int(version.into()))]);
    obj([
        ("jsonrpc", "2.0".into()),
        ("method", "cpl/skip".into()),
        ("params", obj([("textDocument", doc)])),
    ])
}

/// The `cpl/skip` for a message about one document version.
fn skip_for(msg: &Value) -> Option<Value> {
    let doc = msg.at(&["params", "textDocument"]);
    Some(skip(
        doc.get("uri")?.as_str()?,
        doc.get("version")?.as_i64()? as i32,
    ))
}

/// `cpl/cancelRun { id }` stops the run request `id` asked for; nothing else stops a started
/// run (core.md 3: an edit never affects one).
fn stop_runs(msg: &Value, busy: &[Busy]) {
    if msg.get("method").and_then(Value::as_str) != Some("cpl/cancelRun") {
        return;
    }
    let id = msg.at(&["params", "id"]);
    if id.is_null() {
        return;
    }
    for (of, cancel) in busy.iter().filter_map(|b| b.run.as_ref()) {
        if of == id {
            cancel.cancel();
        }
    }
}

fn error(id: Value, code: i64, message: &str) -> Value {
    obj([
        ("jsonrpc", "2.0".into()),
        ("id", id),
        (
            "error",
            obj([("code", Value::Int(code)), ("message", message.into())]),
        ),
    ])
}

/// Each reply as one `Content-Length` frame, in order, flushed.
fn write(out: &mut dyn Write, replies: &[Value]) -> Result<(), Exit> {
    for r in replies {
        let body = cpl_json::to_string(r);
        let framed = write!(out, "Content-Length: {}\r\n\r\n{body}", body.len());
        framed
            .and_then(|()| out.flush())
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::BrokenPipe => Exit::ClosedPipe,
                _ => Exit::Internal,
            })?;
    }
    Ok(())
}

/// Reads frames until input ends or a header is unreadable.
fn read(mut input: impl BufRead, tx: Sender<Event>) {
    loop {
        let mut length = None;
        loop {
            let mut line = String::new();
            match input.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = tx.send(Event::End);
                    return;
                }
                Ok(_) => {}
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("Content-Length:") {
                length = n.trim().parse::<u64>().ok();
            }
        }
        let Some(length) = length else {
            let _ = tx.send(Event::Malformed("a header has no Content-Length".into()));
            let _ = tx.send(Event::End);
            return;
        };
        if length > MAX_FRAME {
            let why = format!("a {length}-byte message is over the {MAX_FRAME}-byte limit");
            let _ = tx.send(Event::Malformed(why));
            let skipped = std::io::copy(&mut Read::take(&mut input, length), &mut std::io::sink());
            if skipped.ok() != Some(length) {
                let _ = tx.send(Event::End);
                return;
            }
            continue;
        }
        let mut body = vec![0; length as usize];
        if input.read_exact(&mut body).is_err() {
            let _ = tx.send(Event::End);
            return;
        }
        let event = match std::str::from_utf8(&body).ok().map(cpl_json::parse) {
            Some(Ok(msg)) => Event::Message(msg),
            _ => Event::Malformed("the message is not JSON".into()),
        };
        if tx.send(event).is_err() {
            return;
        }
    }
}
