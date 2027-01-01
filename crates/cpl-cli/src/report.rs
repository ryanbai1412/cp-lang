//! What a command answers (cli.md 10): text for a person, JSON for a tool, and the exit code.
use cpl_json::Value;

/// How `cpl` exits (spec/tools/cli.md Rcli.1, cli.md 10.2). Release 1 never exits 6 or 7.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Ok = 0,
    /// The files have errors or a check failed.
    Errors = 1,
    Usage = 2,
    /// The program itself failed: a trap, a nonzero exit, a limit.
    ProgramFailed = 3,
    /// The compiler refused a form it does not build yet.
    Unbuilt = 4,
    HostStack = 6,
    Stale = 7,
    Internal = 101,
    /// Whoever read the output closed it.
    ClosedPipe = 141,
}

impl Exit {
    pub fn code(self) -> u8 {
        self as u8
    }
}

/// One command's answer.
#[derive(Debug)]
pub struct Report {
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) json: Value,
    pub(crate) exit: Exit,
    pub(crate) writes: Vec<(String, String)>,
}

impl Report {
    pub(crate) fn new(json: Value, exit: Exit) -> Report {
        Report {
            stdout: Vec::new(),
            stderr: Vec::new(),
            json,
            exit,
            writes: Vec::new(),
        }
    }

    /// What `cpl` prints on stdout without `--json`.
    pub fn text(&self) -> &[u8] {
        &self.stdout
    }

    /// What `cpl` prints on stderr without `--json`.
    pub fn stderr(&self) -> &[u8] {
        &self.stderr
    }

    /// What `cpl` prints with `--json`, alone.
    pub fn json(&self) -> &Value {
        &self.json
    }

    pub fn exit(&self) -> Exit {
        self.exit
    }

    /// The files the command writes (`fmt`, `build`), each path with its new text.
    pub fn writes(&self) -> &[(String, String)] {
        &self.writes
    }
}

/// The line `cpl` prints for a file it could not read.
pub(crate) fn unread(path: &str, why: &str) -> String {
    format!("cpl: {path}: {why}\n")
}

/// Exit 4 is reserved for a compiler refusal with no ordinary errors.
pub(crate) fn compile_exit(diags: &[cpl_api::Diagnostic]) -> Exit {
    let mut errors = diags
        .iter()
        .filter(|d| d.severity == cpl_api::Severity::Error)
        .peekable();
    if errors.peek().is_some() && errors.all(|d| cpl_api::unbuilt(d.code)) {
        Exit::Unbuilt
    } else {
        Exit::Errors
    }
}
