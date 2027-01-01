//! `cpl check` (cli.md 10.1): every diagnostic of each file, through ownership.
use crate::report::unread;
use crate::{Args, Exit, Report};
use cpl_api::{diagnostics_json, render_diagnostics, Depth, FileId, Severity, Snapshot};
use cpl_json::{obj, Value};

pub(crate) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    let fix = args.command == crate::Command::Fix;
    let (snapshot, applied) = if fix {
        let roots = args
            .files
            .iter()
            .filter(|(_, read)| read.is_ok())
            .map(|(path, _)| FileId::new(path))
            .collect::<Vec<_>>();
        crate::now(snapshot.fixed(&roots))
    } else {
        (snapshot.clone(), Default::default())
    };
    let mut writes = Vec::new();
    let mut panel = String::new();
    let mut files = Vec::new();
    let mut exit = Exit::Ok;
    for (path, read) in &args.files {
        let id = FileId::new(path);
        let file = snapshot.file(&id);
        let count = applied.get(&id).copied().unwrap_or_default();
        let (ok, diagnostics, error) = match (read, file) {
            (Ok(()), Some(file)) => {
                if count > 0 {
                    writes.push((path.clone(), file.text().to_string()));
                    panel.push_str(&format!("{path}: applied {count} fixes\n"));
                }
                let diags = crate::now(if args.command == crate::Command::Lint {
                    file.lint()
                } else {
                    file.diagnostics(Depth::Full)
                });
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
        let mut entry = obj([
            ("path", path.as_str().into()),
            ("ok", ok.into()),
            ("diagnostics", Value::Array(diagnostics)),
            ("error", error),
        ]);
        if fix {
            entry
                .as_object_mut()
                .unwrap()
                .insert("applied".into(), count.into());
        }
        files.push(entry);
    }
    if args.command == crate::Command::Lint {
        for (path, text, diagnostics) in crate::now(snapshot.project_lints()) {
            panel.push_str(&render_diagnostics(&diagnostics, path, text));
            files.push(obj([
                ("path", path.into()),
                ("ok", false.into()),
                (
                    "diagnostics",
                    Value::Array(diagnostics_json(&diagnostics, text)),
                ),
                ("error", Value::Null),
            ]));
            exit = Exit::Errors;
        }
    }
    let json = obj([
        ("files", Value::Array(files)),
        ("view", obj([("panel", panel.as_str().into())])),
    ]);
    let mut r = Report::new(json, exit);
    r.writes = writes;
    r.stderr = panel.into_bytes();
    r
}
