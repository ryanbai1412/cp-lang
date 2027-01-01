//! `cpl check` (cli.md 10.1): every diagnostic of each file, through ownership.
use crate::report::unread;
use crate::{Args, Exit, Report};
use cpl_api::{diagnostics_json, render_diagnostics, Depth, FileId, Severity, Snapshot};
use cpl_json::{obj, Value};

pub(crate) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    let migrate = args.command == crate::Command::Migrate;
    let fix = migrate || args.command == crate::Command::Fix;
    let original = snapshot;
    let (snapshot, applied) = if fix {
        let roots = args
            .files
            .iter()
            .filter(|(_, read)| read.is_ok())
            .map(|(path, _)| FileId::new(path))
            .collect::<Vec<_>>();
        crate::now(if migrate {
            snapshot.migrated(&roots)
        } else {
            snapshot.fixed(&roots)
        })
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
                    if migrate {
                        if let Some(before) = original.file(&id) {
                            migration_diff(&mut panel, path, before.text(), file.text());
                        }
                    } else {
                        panel.push_str(&format!("{path}: applied {count} fixes\n"));
                    }
                    if args.check {
                        exit = Exit::Errors;
                    } else {
                        writes.push((path.clone(), file.text().to_string()));
                    }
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
            ("diagnostics", Value::Array(diagnostics)),
        ]);
        let fields = entry.as_object_mut().unwrap();
        if migrate {
            fields.insert("changed".into(), (count > 0).into());
        } else {
            fields.insert("ok".into(), ok.into());
        }
        if !migrate || read.is_err() {
            fields.insert("error".into(), error);
        }
        if fix {
            let applied = if args.check { 0 } else { count };
            fields.insert("applied".into(), applied.into());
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

/// Removed spellings normally change a single token. Keep the preview
/// proportional to the changed lines even in large contest files.
fn migration_diff(out: &mut String, path: &str, before: &str, after: &str) {
    out.push_str(&format!("--- {path}\n+++ {path}\n"));
    let mut old = before.lines();
    let mut new = after.lines();
    let mut line = 0;
    loop {
        let pair = (old.next(), new.next());
        if pair == (None, None) {
            break;
        }
        line += 1;
        if pair.0 == pair.1 {
            continue;
        }
        out.push_str(&format!("@@ -{line} +{line} @@\n"));
        if let Some(text) = pair.0 {
            out.push_str(&format!("-{text}\n"));
        }
        if let Some(text) = pair.1 {
            out.push_str(&format!("+{text}\n"));
        }
    }
}
