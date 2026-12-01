//! Running a program: within a limit, beside an interactor, or kept from an earlier run of the
//! same binary on the same input.

use super::*;
use std::io::{Read, Write};
use std::process::{Command, Stdio};

pub struct Ran {
    /// `None`: killed at the limit.
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

pub fn run_within(mut cmd: Command, input: &[u8], limit: Duration) -> Ran {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    // The input may be gone before a program that fails early reads it.
    let _ = child.stdin.take().unwrap().write_all(input);
    let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let read = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut s = Vec::new();
            let _ = pipe.read_to_end(&mut s);
            String::from_utf8_lossy(&s).into_owned()
        })
    };
    let (out, err) = (read(Box::new(out)), read(Box::new(err)));
    let mut exit = cpl_wait::on_exit(child);
    let status = match exit.within(limit).expect("waiting works") {
        Some(s) => Some(s.code().unwrap_or(-1)),
        None => {
            let _ = exit.kill();
            None
        }
    };
    Ran {
        status,
        stdout: out.join().unwrap(),
        stderr: err.join().unwrap(),
    }
}

/// The solution's binary against the judge's, which reads the hidden test from the file `hidden`
/// and the solution on stdin (R06.4.3): what the solution printed, and exit 0 when both sides
/// end, else the first side's exit that is not 0.
pub fn run_judged(solution: &Path, judge: &Path, hidden: &Path, limit: Duration) -> Ran {
    let mut j = (Command::new(judge).arg(hidden))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the judge starts");
    let mut s = (Command::new(solution))
        .stdin(Stdio::from(j.stdout.take().unwrap()))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the solution starts");
    let (mut to_judge, mut from) = (j.stdin.take().unwrap(), s.stdout.take().unwrap());
    let tee = std::thread::spawn(move || {
        let (mut printed, mut b) = (Vec::new(), [0u8; 4096]);
        while let Ok(n @ 1..) = from.read(&mut b) {
            printed.extend_from_slice(&b[..n]);
            let _ = to_judge.write_all(&b[..n]).and_then(|()| to_judge.flush());
        }
        String::from_utf8_lossy(&printed).into_owned()
    });
    let ended = |c: std::process::Child| {
        let mut exit = cpl_wait::on_exit(c);
        let code = exit.within(limit).expect("waiting works");
        if code.is_none() {
            let _ = exit.kill();
        }
        code.map(|s| s.code().unwrap_or(-1))
    };
    let codes = [ended(s), ended(j)];
    let stdout = tee.join().unwrap_or_default();
    let status = match codes {
        [Some(0), Some(0)] => Some(0),
        _ if codes.contains(&None) => None,
        _ => codes.into_iter().flatten().find(|&c| c != 0),
    };
    Ran {
        status,
        stdout,
        stderr: String::new(),
    }
}

/// FNV-1a, as the build cache keys by.
pub fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h: u64, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// `bin` run on `input`, or the same run kept from before: the same binary bytes on the same
/// input give the same run. Kept under `target/cpl-next/runs` by a hash of both, with the
/// input itself, compared before a hit; written under a name of its own and renamed, so
/// concurrent suites never read half a run. A run killed at the limit is not kept.
/// A tool test's run, which panics if the limit killed it, so a cut-off run's partial output
/// never reaches g++ or a comparison as though it were the whole of it.
pub fn whole(ran: Ran) -> Ran {
    assert!(
        ran.status.is_some(),
        "killed at the {TOOL_LIMIT:?} limit; stdout: {:?}, stderr: {:?}",
        ran.stdout,
        ran.stderr
    );
    ran
}

pub fn run_kept(bin: &Path, input: &[u8], limit: Duration) -> Ran {
    run_kept_on(bin, None, input, limit)
}

/// [`run_kept`] on the judge's stack (`ulimit -s`), as a release run gets it (judge.8).
pub fn run_kept_on(
    bin: &Path,
    judge: Option<&cpl_judge::Profile>,
    input: &[u8],
    limit: Duration,
) -> Ran {
    let runs = cfg().root.join("target/cpl-next/runs");
    let binary = std::fs::read(bin).expect("the built binary is readable");
    let stack = judge.map(|j| j.ulimit()).unwrap_or_default();
    let kept = runs.join(format!(
        "{:016x}-{:016x}{}",
        fnv(&binary),
        fnv(input),
        if stack.is_empty() {
            String::new()
        } else {
            format!("-s{stack}")
        }
    ));
    if let Some(ran) = std::fs::read(&kept).ok().and_then(|b| unkeep(&b, input)) {
        return ran;
    }
    let cmd = match judge {
        Some(j) => {
            let words = j.on_stack(bin.display().to_string());
            let mut cmd = Command::new(&words[0]);
            cmd.args(&words[1..]);
            cmd
        }
        None => Command::new(bin),
    };
    let ran = run_within(cmd, input, limit);
    if let Some(code) = ran.status {
        let mut b = format!("{code} {} {}\n", input.len(), ran.stdout.len()).into_bytes();
        b.extend_from_slice(input);
        b.extend_from_slice(ran.stdout.as_bytes());
        b.extend_from_slice(ran.stderr.as_bytes());
        let tmp = runs.join(format!(
            "{}.{}.{:?}",
            kept.file_name().unwrap().to_str().unwrap(),
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::create_dir_all(&runs)
            .and_then(|()| std::fs::write(&tmp, &b))
            .and_then(|()| std::fs::rename(&tmp, &kept));
    }
    ran
}

/// A kept run, if it was kept for this input.
pub fn unkeep(b: &[u8], input: &[u8]) -> Option<Ran> {
    let end = b.iter().position(|&c| c == b'\n')?;
    let head = std::str::from_utf8(&b[..end]).ok()?;
    let mut nums = head.split(' ');
    let code = nums.next()?.parse().ok()?;
    let (inl, outl): (usize, usize) = (nums.next()?.parse().ok()?, nums.next()?.parse().ok()?);
    let rest = &b[end + 1..];
    if rest.get(..inl)? != input {
        return None;
    }
    let out = rest.get(inl..inl + outl)?;
    let err = &rest[inl + outl..];
    Some(Ran {
        status: Some(code),
        stdout: String::from_utf8(out.to_vec()).ok()?,
        stderr: String::from_utf8(err.to_vec()).ok()?,
    })
}
