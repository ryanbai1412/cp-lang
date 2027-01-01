//! Run seeded comparisons through the workspace.
use crate::{Args, Exit, Report};
use cpl_api::{FileId, Snapshot, StressResult};

pub(crate) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    let (path, read) = &args.files[0];
    let mut writes = Vec::new();
    let (exit, message) = if let Err(e) = read {
        (Exit::Errors, crate::report::unread(path, e))
    } else {
        let file = snapshot.file(&FileId::new(path)).expect("read source");
        match crate::now(file.stress(args.seed, args.cases, &args.saved, args.laws)) {
            Err(ds) => (
                crate::report::compile_exit(&ds),
                cpl_api::render_diagnostics(&ds, path, file.text()),
            ),
            Ok(StressResult::Agree { saved }) => {
                let replayed = match saved {
                    0 => String::new(),
                    1 => "the saved case passes; ".into(),
                    n => format!("the {n} saved cases pass; "),
                };
                (Exit::Ok, format!("{replayed}{} cases agree", args.cases))
            }
            Ok(StressResult::Unsupported(reason)) => (Exit::Unbuilt, reason),
            Ok(StressResult::Failed {
                input,
                reason,
                saved: Some(at),
            }) => (
                Exit::Errors,
                format!("FAIL on the saved case {at}\n{reason}\ninput:\n{input}"),
            ),
            Ok(StressResult::Failed {
                input,
                reason,
                saved: None,
            }) => {
                let at = saved_dir(path).join(format!("stress-{}.in", args.seed));
                let at = at.display().to_string();
                writes.push((at.clone(), input.clone()));
                (
                    Exit::Errors,
                    format!("FAIL\n{reason}\ninput:\n{input}saved to {at}"),
                )
            }
        }
    };
    let mut report = Report::new(cpl_json::obj([("message", message.clone().into())]), exit);
    report.stdout = format!("{}\n", message.trim_end()).into_bytes();
    report.writes = writes;
    report
}

/// Where the failing stress inputs of `d.cp` are kept: `d.tests/` beside it (Rstress.2).
pub(crate) fn saved_dir(path: &str) -> std::path::PathBuf {
    std::path::Path::new(path).with_extension("tests")
}
