//! `cpl/run` (lsp.md 9): builds an open document as a program and runs it on the engine.
use crate::doc::{Doc, Encoding};
use crate::publish;
use cpl_api::{
    Answer, Cancel, LimitKind, Limits, ProgramApi, RunEnd, RunInput, RunResult, Snapshot,
};
use cpl_json::{obj, Value};

/// The run a `cpl/run` asked for, from its params.
pub(crate) fn input(params: &Value) -> RunInput {
    let stdin = params.get("stdin").and_then(Value::as_str).unwrap_or("");
    let limits = params.get("limits");
    let given = |k: &str| limits.and_then(|l| l.get(k)).and_then(Value::as_i64);
    let default = Limits::default();
    RunInput {
        stdin: stdin.as_bytes().to_vec(),
        limits: Limits {
            steps: given("steps").map_or(default.steps, |n| n.max(0) as u64),
            output: given("outputBytes").map_or(default.output, |n| n.max(0) as usize),
        },
    }
}

/// The program a `cpl/run` builds, or the reply's result when the build stops it.
pub(crate) fn build(
    snapshot: &Snapshot,
    doc: &Doc,
    enc: Encoding,
) -> Answer<Result<ProgramApi, Value>> {
    Ok(snapshot.program(&doc.file)?.map_err(|ds| {
        let diagnostics = publish::diagnostics(&ds, doc, enc);
        obj([("kind", "diagnostics".into()), ("diagnostics", diagnostics)])
    }))
}

/// A `cpl/run` taken off the queue (`Server::take_run`): built on the server's thread, run on
/// any, so a host can run it beside the server and cancel it (cli.md 10.3).
pub struct Running {
    id: Value,
    uri: String,
    version: i32,
    work: Result<(ProgramApi, RunInput, Doc, Encoding), Value>,
}

impl Running {
    pub(crate) fn new(
        id: Value,
        uri: String,
        version: i32,
        work: Result<(ProgramApi, RunInput, Doc, Encoding), Value>,
    ) -> Running {
        Running {
            id,
            uri,
            version,
            work,
        }
    }

    /// The request the run answers.
    pub fn id(&self) -> &Value {
        &self.id
    }

    /// The document the run is of.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// The document version the run is of.
    pub fn version(&self) -> i32 {
        self.version
    }

    /// Runs the program, stopping at the next slice once `cancel` trips, and returns the reply.
    pub fn run(self, cancel: &Cancel) -> Value {
        match self.work {
            Err(reply) => reply,
            Ok((program, input, doc, enc)) => {
                let ran = program.run(input, cancel);
                crate::reply(self.id, Ok(result(ran, &self.uri, &doc, enc)))
            }
        }
    }
}

/// The reply's result for a finished run.
fn result(ran: RunResult, uri: &str, doc: &Doc, enc: Encoding) -> Value {
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let lossy = std::str::from_utf8(&ran.stdout).is_err();
    let mut fields = vec![
        ("kind", "ran".into()),
        ("stdout", stdout.into_owned().into()),
        ("stdoutLossy", lossy.into()),
        ("truncated", ran.truncated.into()),
        (
            "stderr",
            String::from_utf8_lossy(&ran.stderr).into_owned().into(),
        ),
        ("steps", Value::Int(ran.steps as i64)),
    ];
    match ran.end {
        RunEnd::Exit(code) => {
            fields.push(("status", "exit".into()));
            fields.push(("exitCode", Value::Int(code.into())));
        }
        RunEnd::Trap { code, message, at } => {
            let mut trap = vec![("code", code.into()), ("message", message.into())];
            if let Some((_, span)) = at.filter(|(file, _)| *file == doc.file) {
                let range = doc.range(span.start, span.end, enc);
                trap.push(("location", obj([("uri", uri.into()), ("range", range)])));
            }
            fields.push(("status", "trap".into()));
            fields.push(("trap", object(trap)));
        }
        RunEnd::Limit(kind) => {
            let kind = match kind {
                LimitKind::Steps => "steps",
                LimitKind::Depth => "depth",
            };
            fields.push(("status", "limit".into()));
            fields.push(("limit", kind.into()));
        }
        RunEnd::Cancelled => fields.push(("status", "cancelled".into())),
    }
    object(fields)
}

fn object(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}
