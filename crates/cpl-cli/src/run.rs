//! `cpl run` (cli.md 10.1): builds a file as a program and runs it on the engine or as judge C++.
mod release;
use crate::report::unread;
use crate::{Args, Exit, Report};
use cpl_api::{
    diagnostics_json, render_diagnostics, Cancel, Code, Diagnostic, FileApi, FileId, LimitKind,
    Limits, RunEnd, RunInput, Severity, Snapshot,
};
use cpl_json::{obj, Value};
use std::time::Instant;

pub(crate) fn judge(args: &Args, snapshot: &Snapshot) -> Report {
    let path = &args.files[0].0;
    let (exit, reason, diagnostic) =
        if let Some((p, Err(why))) = args.files.iter().find(|(_, r)| r.is_err()) {
            (Exit::Errors, unread(p, why), Value::Null)
        } else {
            let id = FileId::new(path);
            let file = snapshot.file(&id).expect("read source");
            match crate::now(file.judge(args.stdin.clone(), args.candidate.to_vec())) {
                Ok(None) => (Exit::Ok, String::new(), Value::Null),
                Ok(Some(d)) => (
                    Exit::ProgramFailed,
                    render_diagnostics(std::slice::from_ref(&d), path, file.text()),
                    place(&file, &d),
                ),
                Err(ds) => (
                    crate::report::compile_exit(&ds),
                    render_diagnostics(&ds, path, file.text()),
                    ds.first().map_or(Value::Null, |d| place(&file, d)),
                ),
            }
        };
    let accepted = exit == Exit::Ok;
    let json = obj([
        ("accepted", accepted.into()),
        (
            "reason",
            if accepted {
                Value::Null
            } else {
                reason.clone().into()
            },
        ),
        ("diagnostic", diagnostic),
    ]);
    let mut report = Report::new(json, exit);
    if !accepted {
        report.stderr = format!("{}\n", reason.trim_end()).into_bytes();
    }
    report
}

pub(crate) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    if args.files.iter().any(|(_, read)| read.is_err()) {
        let mut panel = String::new();
        for (path, read) in &args.files {
            if let Err(why) = read {
                panel.push_str(&unread(path, why));
            }
        }
        return stopped(panel, Value::Null, Vec::new(), Exit::Errors);
    }
    if args.release {
        return release::report(args, snapshot);
    }
    let path = &args.files[0].0;
    let Some(file) = snapshot.file(&FileId::new(path)) else {
        unreachable!("`read` applies every file it reads");
    };
    if file.crosses_to_grader() {
        return graded(args, path);
    }
    let program = match crate::now(snapshot.program(&FileId::new(path))) {
        Ok(p) => p,
        Err(diags) => {
            let errors = diags.iter().filter(|d| d.severity == Severity::Error);
            let first = errors
                .clone()
                .next()
                .map_or(Value::Null, |d| place(&file, d));
            let panel = render_diagnostics(&diags, path, file.text());
            let exit = crate::report::compile_exit(&diags);
            return stopped(panel, first, diagnostics_json(&diags, file.text()), exit);
        }
    };
    if program.requires_cpp() {
        return release::report(args, snapshot);
    }
    let limits = Limits {
        steps: args.steps.unwrap_or(u64::MAX),
        output: usize::MAX,
    };
    let input = RunInput {
        stdin: args.stdin.clone(),
        limits,
    };
    let start = Instant::now();
    let ran = program.run(input, &Cancel::default());
    let time_ms = start.elapsed().as_millis() as i64;
    let (exit, stop) = match ran.end {
        RunEnd::Exit(0) => (Exit::Ok, None),
        RunEnd::Exit(_) => (Exit::ProgramFailed, None),
        RunEnd::Trap { code, message, at } => {
            let span = at
                .filter(|(f, _)| f.path() == path.as_str())
                .map(|(_, s)| s);
            (Exit::ProgramFailed, Some((Some(code), message, span)))
        }
        RunEnd::Limit(LimitKind::Steps) => {
            let message = format!("the run reached its limit of {} steps", ran.steps);
            (Exit::ProgramFailed, Some((None, message, None)))
        }
        RunEnd::Limit(LimitKind::Depth) => {
            let message = "stack overflow: the calls went deeper than the engine allows".into();
            (Exit::ProgramFailed, Some((None, message, None)))
        }
        RunEnd::Cancelled => unreachable!("nothing cancels a `cpl run`"),
    };
    let mut stderr = ran.stderr;
    let mut error = None;
    if let Some((code, message, span)) = stop {
        let (text, diagnostic) = trap(&file, path, code, &message, span);
        stderr.extend_from_slice(text.as_bytes());
        error = Some(diagnostic);
    }
    finished(
        ran.stdout,
        stderr,
        time_ms,
        ran.steps,
        ran.truncated,
        exit,
        error,
    )
}

/// A run of a program whose fns cross to the judge's grader links that grader: `--grader`, or a
/// `grader.cpp` beside the program (R10.1.3). With none, the run is an error naming `--grader`.
fn graded(args: &Args, path: &str) -> Report {
    let beside = std::path::Path::new(path).with_file_name("grader.cpp");
    let found = beside.is_file().then(|| beside.display().to_string());
    let Some(grader) = args.grader.clone().or(found) else {
        let panel = format!(
            "error: {path} has `@grader` fns, which the judge's grader calls: pass \
             `--grader grader.cpp`, or put a `grader.cpp` beside it\n"
        );
        return stopped(panel, Value::Null, Vec::new(), Exit::Usage);
    };
    let panel = format!("unbuilt: `cpl run` does not link the grader {grader} yet\n");
    stopped(panel, Value::Null, Vec::new(), Exit::Unbuilt)
}

fn finished(
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    time_ms: i64,
    steps: u64,
    truncated: bool,
    exit: Exit,
    error: Option<Value>,
) -> Report {
    let mut panel = String::from_utf8_lossy(&stdout).into_owned();
    panel.push_str(&String::from_utf8_lossy(&stderr));
    let mut view = vec![("panel", panel.into())];
    let mut fields = vec![
        (
            "stdout",
            String::from_utf8_lossy(&stdout).into_owned().into(),
        ),
        (
            "stderr",
            String::from_utf8_lossy(&stderr).into_owned().into(),
        ),
        ("time_ms", Value::Int(time_ms)),
        ("step_count", Value::Int(steps as i64)),
        ("truncated", truncated.into()),
    ];
    if let Some(e) = error {
        view.push(("diagnostic", e.clone()));
        fields.push(("error", e));
    }
    fields.push(("view", object(view)));
    let mut r = Report::new(object(fields), exit);
    r.stdout = stdout;
    r.stderr = stderr;
    r
}

/// A run that did not start: why, as text and JSON.
fn stopped(panel: String, error: Value, diagnostics: Vec<Value>, exit: Exit) -> Report {
    let mut view = vec![("panel", panel.as_str().into())];
    let mut fields = vec![
        ("stdout", "".into()),
        ("stderr", "".into()),
        ("time_ms", Value::Int(0)),
        ("step_count", Value::Int(0)),
        ("truncated", false.into()),
    ];
    if !error.is_null() {
        view.push(("diagnostic", error.clone()));
        fields.push(("error", error));
    }
    fields.push(("diagnostics", Value::Array(diagnostics)));
    fields.push(("view", object(view)));
    let mut r = Report::new(object(fields), exit);
    r.stderr = panel.into_bytes();
    r
}

/// A trap or limit as the diagnostic `cpl_api::render_diagnostics` prints (`error[R0001]: ...`) and as
/// the JSON `error` object.
fn trap(
    file: &FileApi<'_>,
    path: &str,
    code: Option<&'static str>,
    message: &str,
    span: Option<cpl_api::Span>,
) -> (String, Value) {
    let Some(span) = span else {
        let text = match code {
            Some(c) => format!("error[{c}]: {message}\n"),
            None => format!("error: {message}\n"),
        };
        let json = obj([
            ("line", Value::Null),
            ("code", code.map_or(Value::Null, Into::into)),
            ("message", message.into()),
        ]);
        return (text, json);
    };
    let d = Diagnostic::error(Code(code.unwrap_or("R0000")), span, message);
    (
        render_diagnostics(std::slice::from_ref(&d), path, file.text()),
        place(file, &d),
    )
}

/// `{"line", "col", "code", "message", "help"?}`, 1-based.
fn place(file: &FileApi<'_>, d: &Diagnostic) -> Value {
    let (line, col) = file.line_index().line_col(d.span.start);
    let mut fields = vec![
        ("line", Value::Int(line as i64 + 1)),
        ("col", Value::Int(col as i64 + 1)),
        ("code", d.code.0.into()),
        ("message", d.message.as_str().into()),
    ];
    if let Some(h) = &d.help {
        fields.push(("help", h.as_str().into()));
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
