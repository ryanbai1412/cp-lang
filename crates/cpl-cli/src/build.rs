//! Produce the same compact, source-bearing C++ as the judge pipeline.
use crate::{now, Args, Exit, Report};
use cpl_api::{render_diagnostics, resolve_judge, CppFile, FileId, Fit, JudgeProfile, Snapshot};
use cpl_json::{obj, Value};

pub(crate) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    let checks = args.checks.unwrap_or_default();
    let (cpp, judge) = match emit(args, snapshot, checks) {
        Ok(pair) => pair,
        Err(report) => return report,
    };
    let output = args.output.clone().expect("build has an output path");
    generated(output, cpp, judge, checks)
}

pub(crate) fn emit(
    args: &Args,
    snapshot: &Snapshot,
    checks: cpl_api::JudgeChecks,
) -> Result<(CppFile, JudgeProfile), Report> {
    let (path, read) = &args.files[0];
    if let Err(why) = read {
        return Err(failed(crate::report::unread(path, why)));
    }
    let id = FileId::new(path);
    let file = snapshot.file(&id).expect("read applied this file");
    let judge = match resolve_judge(path.as_ref(), file.text(), args.judge.as_deref()) {
        Ok(profile) => profile,
        Err(why) => {
            let mut report = failed(format!("cpl: {why}\n"));
            report.exit = Exit::Usage;
            return Err(report);
        }
    };
    let cpp = match now(snapshot.emit_cpp_with_checks(&id, &judge, checks)) {
        Ok(cpp) => cpp,
        Err(diags) => {
            let mut report = failed(render_diagnostics(&diags, path, file.text()));
            report.exit = crate::report::compile_exit(&diags);
            return Err(report);
        }
    };
    Ok((cpp, judge))
}

fn failed(message: String) -> Report {
    let mut report = Report::new(obj([("error", message.as_str().into())]), Exit::Errors);
    report.stderr = message.into_bytes();
    report
}

fn generated(
    output: String,
    cpp: CppFile,
    judge: JudgeProfile,
    checks: cpl_api::JudgeChecks,
) -> Report {
    let bytes = cpp.text.len();
    let limit = cpp.limit;
    let body = &cpp.text[cpp.sizes[0].1..];
    if let Some(why) = judge.unsupported(body) {
        return failed(format!("cpl: {why}\n"));
    }
    let warning = match cpp.fit() {
        Fit::Fits => String::new(),
        Fit::Warn => format!("warning[W0201]: {bytes} bytes, over half the {limit}-byte limit\n"),
        Fit::Over => {
            let mut message = format!(
                "cpl: {bytes} bytes, over the {limit}-byte limit of judge `{}`\nsize of the C++ by part:\n",
                judge.name
            );
            for (part, size) in &cpp.sizes {
                message.push_str(&format!("  {part}: {size} bytes\n"));
            }
            return failed(message);
        }
    };
    let json = obj([
        ("path", output.as_str().into()),
        ("bytes", Value::Int(bytes as i64)),
        ("limit", Value::Int(limit as i64)),
        ("judge", judge.name.as_str().into()),
        ("checks", checks.name().into()),
        (
            "sizes",
            Value::Array(
                cpp.sizes
                    .iter()
                    .map(|(label, bytes)| size(label, *bytes))
                    .collect(),
            ),
        ),
    ]);
    let mut report = Report::new(json, Exit::Ok);
    report.stderr = format!("{warning}For {}\n", judge.stamp()).into_bytes();
    if output == "-" {
        report.stdout = cpp.text.into_bytes();
    } else {
        report.stdout = format!("{output} ({bytes} bytes)\n").into_bytes();
        report.writes.push((output, cpp.text));
    }
    report
}

fn size(label: &str, bytes: usize) -> Value {
    let (part, name) = label.split_once(' ').unwrap_or((label, ""));
    obj([
        ("part", part.into()),
        ("name", name.into()),
        ("bytes", Value::Int(bytes as i64)),
    ])
}
