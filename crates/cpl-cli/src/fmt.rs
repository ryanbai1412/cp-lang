//! `cpl fmt` (cli.md 10.1): lays out each file through the api's one formatter.
use crate::report::unread;
use crate::{Args, Exit, Report};
use cpl_api::{diagnostics_json, render_diagnostics, FileId, FormatError, Snapshot};
use cpl_json::{obj, Value};

pub(crate) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    let (mut panel, mut stdout) = (String::new(), Vec::new());
    let (mut files, mut writes) = (Vec::new(), Vec::new());
    let mut exit = Exit::Ok;
    for (path, read) in &args.files {
        let mut entry = |changed: bool, ok: bool, diagnostics: Vec<Value>, error: Value| {
            files.push(obj([
                ("path", path.as_str().into()),
                ("changed", changed.into()),
                ("ok", ok.into()),
                ("diagnostics", Value::Array(diagnostics)),
                ("error", error),
            ]))
        };
        let file = match (read, snapshot.file(&FileId::new(path))) {
            (Ok(()), Some(file)) => file,
            (Err(why), _) => {
                panel.push_str(&unread(path, why));
                exit = Exit::Errors;
                entry(false, false, Vec::new(), why.as_str().into());
                continue;
            }
            (Ok(()), None) => unreachable!("`read` applies every file it reads"),
        };
        let style = args.styles.get(path).copied().unwrap_or_default();
        match file.format(&style) {
            Ok(out) => {
                let changed = out != **file.text();
                if path == "-" {
                    stdout.extend_from_slice(out.as_bytes());
                } else if changed && args.check {
                    panel.push_str(&format!("{path}: would be reformatted\n"));
                    exit = Exit::Errors;
                } else if changed {
                    panel.push_str(&format!("{path}: formatted\n"));
                    writes.push((path.clone(), out));
                }
                entry(changed, !(changed && args.check), Vec::new(), Value::Null);
            }
            Err(FormatError::Lex(diags)) => {
                panel.push_str(&render_diagnostics(&diags, path, file.text()));
                let why = FormatError::Lex(diags.clone()).to_string();
                exit = exit.max_errors();
                entry(
                    false,
                    false,
                    diagnostics_json(&diags, file.text()),
                    why.into(),
                );
            }
            Err(e @ FormatError::Internal(_)) => {
                panel.push_str(&format!("cpl: {path}: {e}; the file is left alone\n"));
                exit = Exit::Internal;
                entry(false, false, Vec::new(), e.to_string().into());
            }
        }
    }
    let mut r = Report::new(obj([("files", Value::Array(files))]), exit);
    r.stdout = stdout;
    r.stderr = panel.into_bytes();
    r.writes = writes;
    r
}

impl Exit {
    /// `Errors`, unless something worse already happened.
    fn max_errors(self) -> Exit {
        match self {
            Exit::Ok => Exit::Errors,
            worse => worse,
        }
    }
}
