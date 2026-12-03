//! `cpl check` (cli.md 10.1): every diagnostic of each file, through ownership.
use crate::report::unread;
use crate::{Args, Exit, Report};
use cpl_api::{diagnostics_json, render_diagnostics, Depth, FileId, Severity, Snapshot};
use cpl_json::{obj, Value};

pub(crate) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    let mut panel = String::new();
    let mut files = Vec::new();
    let mut exit = Exit::Ok;
    for (path, read) in &args.files {
        let file = snapshot.file(&FileId::new(path));
        let (ok, diagnostics, error) = match (read, file) {
            (Ok(()), Some(file)) => {
                let diags = crate::now(file.diagnostics(Depth::Full));
                panel.push_str(&render_diagnostics(&diags, path, file.text()));
                let ok = !diags.iter().any(|d| d.severity == Severity::Error);
                (ok, diagnostics_json(&diags, file.text()), Value::Null)
            }
            (Err(why), _) => {
                panel.push_str(&unread(path, why));
                (false, Vec::new(), why.as_str().into())
            }
            (Ok(()), None) => unreachable!("`read` applies every file it reads"),
        };
        if !ok {
            exit = Exit::Errors;
        }
        files.push(obj([
            ("path", path.as_str().into()),
            ("ok", ok.into()),
            ("diagnostics", Value::Array(diagnostics)),
            ("error", error),
        ]));
    }
    let json = obj([
        ("files", Value::Array(files)),
        ("view", obj([("panel", panel.as_str().into())])),
    ]);
    let mut r = Report::new(json, exit);
    r.stderr = panel.into_bytes();
    r
}
