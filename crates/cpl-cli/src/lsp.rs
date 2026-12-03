//! `cpl lsp` (cli.md 10.3): the language server on stdio. A reader thread parses frames into a
//! channel; the loop hands the server every waiting message, then one tick, and blocks only when
//! the server is idle, as the browser worker does. A `cpl/run` runs on its own thread, so messages
//! keep flowing while it runs and `cpl/cancelRun` or an edit can stop it.
use crate::Exit;
use cpl_api::{Cancel, Workspace};
use cpl_json::{obj, Value};
use cpl_lsp::Server;
use std::io::{BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Sender};
use std::thread;

const PARSE_ERROR: i64 = -32700;
const INTERNAL_ERROR: i64 = -32603;

enum Event {
    Message(Value),
    /// A frame whose body is not JSON.
    Malformed(String),
    /// Run `key` finished with this reply.
    Ran(u64, Value),
    /// End of input, or a header that could not be read.
    End,
}

/// Serves until `exit`: 0 after `shutdown`, else 1; input ending first finishes the work, then 1.
pub fn serve(input: impl BufRead + Send + 'static, out: &mut dyn Write) -> Exit {
    let (tx, rx) = channel();
    let frames = tx.clone();
    thread::spawn(move || read(input, frames));
    let mut server = Server::new(Workspace::disk());
    let mut runs: Vec<(u64, String, Cancel)> = Vec::new();
    let mut next_key = 0;
    let mut ended = false;
    loop {
        let event = if server.idle() && !(ended && runs.is_empty()) {
            rx.recv().ok()
        } else {
            rx.try_recv().ok()
        };
        let replies = match event {
            Some(Event::Message(msg)) => {
                stop_runs(&msg, &runs);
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
            Some(Event::Ran(key, reply)) => {
                runs.retain(|(k, ..)| *k != key);
                vec![reply]
            }
            Some(Event::End) => {
                ended = true;
                Vec::new()
            }
            None if ended && server.idle() && runs.is_empty() => return Exit::Errors,
            None => match server.take_run() {
                Some(run) => {
                    let (key, cancel, tx) = (next_key, Cancel::default(), tx.clone());
                    next_key += 1;
                    runs.push((key, run.uri().to_string(), cancel.clone()));
                    thread::spawn(move || {
                        let id = run.id().clone();
                        let reply = catch_unwind(AssertUnwindSafe(|| run.run(&cancel)))
                            .unwrap_or_else(|_| {
                                error(id, INTERNAL_ERROR, "the run hit a compiler bug")
                            });
                        let _ = tx.send(Event::Ran(key, reply));
                    });
                    Vec::new()
                }
                None => {
                    let work = server.next();
                    let skip = work.as_ref().map(|w| skip(w.uri, w.version));
                    let asked = work.and_then(|w| w.id.cloned());
                    guarded(&mut server, Server::tick, skip, asked)
                }
            },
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
    if let Ok(replies) = catch_unwind(AssertUnwindSafe(|| f(server))) {
        return replies;
    }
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

/// `cpl/cancelRun`, and any change to a document, stop that document's runs.
fn stop_runs(msg: &Value, runs: &[(u64, String, Cancel)]) {
    let method = msg.get("method").and_then(Value::as_str);
    if !matches!(
        method,
        Some("cpl/cancelRun" | "textDocument/didChange" | "textDocument/didClose")
    ) {
        return;
    }
    let uri = msg.at(&["params", "textDocument", "uri"]).as_str();
    for (_, of, cancel) in runs {
        if uri == Some(of.as_str()) {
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
                length = n.trim().parse::<usize>().ok();
            }
        }
        let Some(length) = length else {
            let _ = tx.send(Event::End);
            return;
        };
        let mut body = vec![0; length];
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
