//! Produce the same compact, source-bearing C++ as the judge pipeline.
use crate::{now, Args, Exit, Report};
use cpl_api::{judge_of, render_diagnostics, CppFile, FileId, Fit, JudgeProfile, Snapshot};
use cpl_json::{obj, Value};

pub(crate) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    let (path, read) = &args.files[0];
    if let Err(why) = read {
        return failed(crate::report::unread(path, why));
    }
    let id = FileId::new(path);
    let file = snapshot.file(&id).expect("read applied this file");
    let judge = match judge_of(file.text()) {
        Ok(profile) => profile,
        Err(why) => return failed(format!("cpl: {why}\n")),
    };
    let cpp = match now(snapshot.emit_cpp(&id, &judge)) {
        Ok(cpp) => cpp,
        Err(diags) => {
            let mut report = failed(render_diagnostics(&diags, path, file.text()));
            report.exit = crate::report::compile_exit(&diags);
            return report;
        }
    };
    let output = args.output.clone().expect("build has an output path");
    generated(output, cpp, judge)
}

fn failed(message: String) -> Report {
    let mut report = Report::new(obj([("error", message.as_str().into())]), Exit::Errors);
    report.stderr = message.into_bytes();
    report
}

fn generated(output: String, cpp: CppFile, judge: JudgeProfile) -> Report {
    let bytes = cpp.text.len();
    let limit = cpp.limit;
    let body = cpp
        .text
        .split_once("*/\n")
        .map_or(cpp.text.as_str(), |(_, body)| body);
    if let Some(why) = judge.unsupported(body) {
        return failed(format!("cpl: {why}\n"));
    }
    let warning = match cpp.fit() {
        Fit::Fits => String::new(),
        Fit::Warn => format!("warning[W0201]: {bytes} bytes, over half the {limit}-byte limit\n"),
        Fit::Over => return failed(format!("cpl: {bytes} bytes, over the {limit}-byte limit\n")),
    };
    let json = obj([
        ("path", output.as_str().into()),
        ("bytes", Value::Int(bytes as i64)),
        ("limit", Value::Int(limit as i64)),
        ("judge", judge.name.as_str().into()),
        ("checks", "none".into()),
        (
            "sizes",
            Value::Array(vec![
                size("source", bytes - body.len()),
                size("cpp", body.len()),
            ]),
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

fn size(part: &str, bytes: usize) -> Value {
    obj([
        ("part", part.into()),
        ("name", "".into()),
        ("bytes", Value::Int(bytes as i64)),
    ])
}
