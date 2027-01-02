//! `cpl/run` and `cpl/build` (lsp.md 9): builds an open document as a program, then runs it on
//! the engine or answers its C++.
use crate::doc::{Doc, Encoding};
use crate::publish;
use cpl_api::{
    Answer, Cancel, Diagnostic, JudgeProfile, LimitKind, Limits, PreparedRun, RunEnd, RunEvent,
    RunEventKind, RunInput, RunRecording, RunResult, Snapshot,
};
use cpl_json::{obj, Value};

/// What a program request wants of the program it builds.
pub(crate) enum Want {
    /// `cpl/run`: a run on this input.
    Run {
        input: RunInput,
        record: bool,
        cases: bool,
        stress: Option<Value>,
    },
    /// `cpl/build`: the C++ to submit.
    Build,
}

impl Want {
    pub(crate) fn of(method: &str, params: &Value) -> Want {
        match method {
            "cpl/build" => Want::Build,
            _ => Want::Run {
                input: input(params),
                stress: params.get("stress").cloned(),
                record: params.get("record").and_then(Value::as_bool) == Some(true),
                cases: params.get("caseSpans").and_then(Value::as_bool) == Some(true),
            },
        }
    }

    pub(crate) fn method(&self) -> &'static str {
        match self {
            Want::Run { .. } => "cpl/run",
            Want::Build => "cpl/build",
        }
    }
}

/// The run a `cpl/run` asked for, from its params. A client may lower the limits, never raise
/// them past the defaults, which are the server's maxima.
pub(crate) fn input(params: &Value) -> RunInput {
    let stdin = params.get("stdin").and_then(Value::as_str).unwrap_or("");
    let limits = params.get("limits");
    let given = |k: &str| limits.and_then(|l| l.get(k)).and_then(Value::as_i64);
    let most = Limits::default();
    let clamp = |n: i64, most: u64| n.clamp(0, i64::try_from(most).unwrap_or(i64::MAX)) as u64;
    RunInput {
        stdin: stdin.as_bytes().to_vec(),
        limits: Limits {
            steps: given("steps").map_or(most.steps, |n| clamp(n, most.steps)),
            output: given("outputBytes")
                .map_or(most.output, |n| clamp(n, most.output as u64) as usize),
        },
    }
}

/// The program a `cpl/run` builds, or the reply's result when the build stops it.
pub(crate) fn build(
    snapshot: &Snapshot,
    uri: &str,
    doc: &Doc,
    enc: Encoding,
    input: RunInput,
    record: bool,
    stress: Option<Value>,
) -> Answer<Result<PreparedRun, Value>> {
    if let Some(request) = stress {
        let roles = doc
            .roles
            .get_or_init(|| cpl_api::StressRoles::discover(&doc.text));
        let invalid = || {
            Err(obj([
                ("kind", "invalid".into()),
                ("message", "Invalid stress request".into()),
            ]))
        };
        let step = match request.at(&["action"]).as_str() {
            Some("plan") => return Ok(Err(plan(snapshot, doc, roles)?)),
            Some("generate") => {
                let (Some(seed), Some(index)) = (
                    request.at(&["seed"]).as_u64(),
                    request.at(&["index"]).as_u64(),
                ) else {
                    return Ok(invalid());
                };
                cpl_api::StressStep::Generate { seed, index }
            }
            Some("brute") => {
                let Some(name) = request.at(&["name"]).as_str() else {
                    return Ok(invalid());
                };
                cpl_api::StressStep::Brute(name.into())
            }
            _ => return Ok(invalid()),
        };
        return Ok(match roles.prepare(snapshot, &doc.file, step, input)? {
            Ok(cpl_api::StressAction::Run(run)) => Ok(run),
            Ok(cpl_api::StressAction::Input(text)) => {
                Err(obj([("kind", "generated".into()), ("input", text.into())]))
            }
            Err(ds) => Err(stopped(&ds, uri, doc, enc)),
        });
    }
    Ok(snapshot
        .prepare_run(&doc.file, input, record)?
        .map_err(|ds| stopped(&ds, uri, doc, enc)))
}

/// The reply's result for a `cpl/build` for `profile`: the C++ to submit, its size in bytes, the
/// judge's source limit, where the size stands against it and the judge; or the diagnostics that
/// stop it.
pub(crate) fn emit(
    snapshot: &Snapshot,
    profile: &JudgeProfile,
    uri: &str,
    doc: &Doc,
    enc: Encoding,
) -> Answer<Value> {
    Ok(match snapshot.emit_cpp(&doc.file, profile)? {
        Ok(cpp) => obj([
            ("kind", "built".into()),
            ("bytes", Value::Int(cpp.text.len() as i64)),
            ("limit", Value::Int(cpp.limit as i64)),
            ("fit", cpp.fit().name().into()),
            (
                "judge",
                obj([
                    ("name", profile.name.as_str().into()),
                    ("title", profile.title.as_str().into()),
                ]),
            ),
            ("cpp", cpp.text.into()),
        ]),
        Err(ds) => stopped(&ds, uri, doc, enc),
    })
}

/// The reply's result for a build that `ds` stop.
fn stopped(ds: &[Diagnostic], uri: &str, doc: &Doc, enc: Encoding) -> Value {
    let diagnostics = publish::diagnostics(ds, uri, doc, enc);
    obj([("kind", "diagnostics".into()), ("diagnostics", diagnostics)])
}

/// A `cpl/run` or `cpl/build` taken off the queue (`Server::step`): built on the server's
/// thread, run on any, so a host can run it beside the server and cancel it (cli.md 10.3).
pub(crate) struct Running {
    id: Value,
    uri: String,
    work: Result<(PreparedRun, Doc, Encoding, bool), Value>,
}

impl Running {
    pub(crate) fn new(
        id: Value,
        uri: String,
        work: Result<(PreparedRun, Doc, Encoding, bool), Value>,
    ) -> Running {
        Running { id, uri, work }
    }

    /// Runs the program, stopping at the next slice once `cancel` trips, and returns the reply.
    pub(crate) fn run(self, cancel: &Cancel) -> Value {
        match self.work {
            Err(reply) => reply,
            Ok((program, doc, enc, cases)) => {
                let counted = program.counted_cases();
                let (ran, recording, spans) =
                    program.run_with_cases(cancel, if cases { 4096 } else { 0 });
                crate::reply(
                    self.id,
                    Ok(result(ran, recording, spans, counted, &self.uri, &doc, enc)),
                )
            }
        }
    }
}

/// The reply's result for a finished run.
fn result(
    ran: RunResult,
    recording: Option<RunRecording>,
    spans: cpl_api::RunSpans,
    counted: bool,
    uri: &str,
    doc: &Doc,
    enc: Encoding,
) -> Value {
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
    if !spans.debug.is_empty() && !lossy && !ran.truncated {
        fields.push((
            "debugWrites",
            Value::Array(
                spans
                    .debug
                    .into_iter()
                    .map(|(at, end, owner)| {
                        let mut write = vec![Value::Int(at as i64), Value::Int(end as i64)];
                        if let Some(index) = owner {
                            write.push(Value::Int(index as i64));
                        }
                        Value::Array(write)
                    })
                    .collect(),
            ),
        ));
    }
    let spans = spans.cases;
    if !spans.is_empty() && !lossy && !ran.truncated {
        fields.push(("countedCases", counted.into()));
        let range = |r: std::ops::Range<usize>| {
            Value::Array(vec![Value::Int(r.start as i64), Value::Int(r.end as i64)])
        };
        fields.push((
            "caseSpans",
            Value::Array(
                spans
                    .into_iter()
                    .map(|span| {
                        obj([
                            ("input", range(span.input)),
                            ("output", range(span.output)),
                            ("complete", span.complete.into()),
                        ])
                    })
                    .collect(),
            ),
        ));
    }
    if let Some(recording) = recording {
        let events = recording
            .events
            .into_iter()
            .map(|e| event(e, doc, enc))
            .collect();
        fields.push((
            "recording",
            obj([
                ("truncated", recording.truncated.into()),
                ("events", Value::Array(events)),
            ]),
        ));
    }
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

fn event(e: RunEvent, doc: &Doc, enc: Encoding) -> Value {
    let kind = match e.kind {
        RunEventKind::Enter => "enter",
        RunEventKind::Exit => "exit",
        RunEventKind::Write => "write",
        RunEventKind::Bind => "bind",
    };
    let mut fields = vec![
        ("kind", kind.into()),
        ("name", e.name.into()),
        ("func", e.func.into()),
        ("frame", e.frame.into()),
        ("depth", e.depth.into()),
        (
            "values",
            Value::Array(e.values.into_iter().map(Value::from).collect()),
        ),
    ];
    if let Some(span) = e.span {
        fields.push(("range", doc.range(span.start, span.end, enc)));
    }
    if let Some(binding) = e.binding {
        fields.push(("binding", binding.into()));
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

/// Browser offsets use UTF-16 code units even when the preceding text includes
/// non-ASCII comments. Bounds travel as strings to preserve all Int bits.
fn plan(snapshot: &Snapshot, doc: &Doc, roles: &cpl_api::StressRoles) -> Answer<Value> {
    let outline = match snapshot.file(&doc.file) {
        Some(file) => file.outline()?,
        None => &[],
    };
    let offset = |name: &str| {
        outline
            .iter()
            .find(|item| item.name == name)
            .map_or(Value::Null, |item| {
                Value::Int(
                    doc.text[..item.name_range.start as usize]
                        .encode_utf16()
                        .count() as i64,
                )
            })
    };
    let choices = roles
        .alternatives
        .iter()
        .map(|(name, of)| {
            obj([
                ("name", name.as_str().into()),
                ("of", of.as_str().into()),
                ("offset", offset(name)),
                ("solution", offset(of)),
            ])
        })
        .collect();
    let generators = roles
        .generators
        .iter()
        .map(|name| obj([("name", name.as_str().into()), ("offset", offset(name))]))
        .collect();
    let ranges = roles
        .ranges(snapshot, &doc.file)?
        .unwrap_or_default()
        .into_iter()
        .map(|(lo, hi)| obj([("lo", lo.to_string().into()), ("hi", hi.to_string().into())]))
        .collect();
    Ok(obj([
        ("kind", "plan".into()),
        ("choices", Value::Array(choices)),
        ("generators", Value::Array(generators)),
        ("ranges", Value::Array(ranges)),
    ]))
}
