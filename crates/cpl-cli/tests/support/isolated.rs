//! `cpl` in a process of its own. A program that crashes the old pipeline aborts it (a stack
//! overflow does not unwind), so run in process it takes the whole test binary with it; run
//! here, it costs that program's row (coordinator ruling 7, 2026-11-29).

use std::io::{Read, Write};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

pub struct Ran {
    pub stdout: Vec<u8>,
    pub stderr: String,
    /// The exit status, 128 + the signal that ended it, or `None` past the time limit.
    pub code: Option<i32>,
}

impl Ran {
    /// Whether `cpl` crashed (a panic's 101, a signal) or ran out of time, rather than answered.
    pub fn crashed(&self) -> bool {
        self.code.is_none_or(|c| c >= 101)
    }

    /// How it ended, for a row: `exit N` or `past the time limit`, and its last line of stderr.
    pub fn ended(&self) -> String {
        let how = self
            .code
            .map_or_else(|| "past the time limit".into(), |c| format!("exit {c}"));
        match self.stderr.lines().rev().find(|l| !l.trim().is_empty()) {
            Some(last) => format!("{how}: {}", last.trim()),
            None => how,
        }
    }
}

/// `cpl <args>` on `input`, killed after `limit`.
pub fn cpl<S: AsRef<std::ffi::OsStr>>(args: &[S], input: &[u8], limit: Duration) -> Ran {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cpl"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cpl starts");
    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_vec();
    std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let read = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            bytes
        })
    };
    let out = read(Box::new(child.stdout.take().unwrap()));
    let err = read(Box::new(child.stderr.take().unwrap()));
    let mut exit = cpl_wait::on_exit(child);
    let code = match exit.within(limit).expect("waits for cpl") {
        Some(status) => Some(code_of(status)),
        None => {
            let _ = exit.kill();
            None
        }
    };
    Ran {
        stdout: out.join().unwrap_or_default(),
        stderr: String::from_utf8_lossy(&err.join().unwrap_or_default()).into_owned(),
        code,
    }
}

fn code_of(status: ExitStatus) -> i32 {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return 128 + signal;
    }
    status.code().unwrap_or(-1)
}
