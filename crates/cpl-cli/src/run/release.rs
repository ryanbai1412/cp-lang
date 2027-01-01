//! Compile the judge translation unit and run it with the profile's stack.
use crate::{Args, Exit, Report};
use cpl_api::{JudgeChecks, JudgeProfile, Snapshot};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Instant;

pub(super) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    let checks = args.checks.unwrap_or(JudgeChecks::All);
    let (cpp, judge) = match crate::build::emit(args, snapshot, checks) {
        Ok(pair) => pair,
        Err(report) => {
            return super::stopped(
                String::from_utf8_lossy(report.stderr()).into_owned(),
                cpl_json::Value::Null,
                Vec::new(),
                report.exit(),
            )
        }
    };
    match run(&judge, &cpp.text, &args.stdin) {
        Ok(report) => report,
        Err(error) => super::stopped(
            format!("cpl: {error}\n"),
            cpl_json::Value::Null,
            Vec::new(),
            Exit::Errors,
        ),
    }
}

fn run(judge: &JudgeProfile, cpp: &str, input: &[u8]) -> io::Result<Report> {
    let dir = Scratch::new()?;
    let source = dir.0.join("solution.cpp");
    let binary = dir.0.join("solution");
    fs::write(&source, cpp)?;
    let local = judge.host();
    let build = Command::new(&local.compiler)
        .args(&local.flags)
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .map_err(|e| io::Error::new(e.kind(), format!("cannot start {}: {e}", local.compiler)))?;
    if !build.status.success() {
        return Err(io::Error::other(format!(
            "{} failed: {}",
            local.compiler,
            String::from_utf8_lossy(&build.stderr)
        )));
    }
    let stdin = dir.0.join("input");
    fs::write(&stdin, input)?;
    let command = judge.on_stack(
        binary
            .into_os_string()
            .into_string()
            .map_err(|_| io::Error::other("temporary path is not UTF-8"))?,
    );
    let start = Instant::now();
    let mut output = Command::new(&command[0])
        .args(&command[1..])
        .stdin(Stdio::from(fs::File::open(stdin)?))
        .output()?;
    let elapsed = start.elapsed().as_millis() as i64;
    let exit = match output.status.code() {
        Some(0) => Exit::Ok,
        Some(6 | 125) => Exit::HostStack,
        Some(2) => Exit::Usage,
        Some(_) => Exit::ProgramFailed,
        None => {
            output
                .stderr
                .extend_from_slice(b"cpl: the program crashed\n");
            Exit::ProgramFailed
        }
    };
    Ok(super::finished(
        output.stdout,
        output.stderr,
        elapsed,
        0,
        false,
        exit,
        None,
    ))
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> io::Result<Self> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        for n in 0..100 {
            let dir = std::env::temp_dir().join(format!("cpl-run-{}-{n}", std::process::id()));
            match builder.create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other(
            "cannot allocate a temporary run directory",
        ))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
