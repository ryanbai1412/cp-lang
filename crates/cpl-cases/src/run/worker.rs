//! The `cpl-harness --all` workers that compile and run the cases, and the files each case's
//! runs leave.

use super::*;
use std::io::Write;
use std::process::{Command, Stdio};

/// The judge a case is built for, as `cpl-driver --judge` takes it: the harness resolves it the
/// way a build does, from the `cp.toml` a `// file:` header put beside the case, or else as
/// one with no project config; the compiler only reads it.
pub fn judge(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let p = match path.parent().is_some_and(|d| d.join("cp.toml").is_file()) {
        true => cpl_judge::resolve(path, &text, None).ok()?,
        false => cpl_judge::of(&text)?,
    };
    Some(format!("{}={}", p.name, p.memory_mb))
}

/// `cpl-harness FILE FLAGS`: a `cpl-dev` command, or a reference interpreter's run (`--raw`,
/// `--canonical`).
pub fn next(path: &Path, flags: &[&str], input: &[u8], limit: Duration) -> Ran {
    let mut cmd = Command::new(&cfg().bin);
    cmd.arg(path).args(flags);
    if let Some(j) = judge(path) {
        cmd.args(["--judge", &j]);
    }
    run_within(cmd, input, limit)
}

/// Always report measurements under the original case, even when companion
/// files require the worker to compile a temporary copy.
#[derive(Clone, Copy)]
pub struct CasePaths<'a> {
    pub original: &'a Path,
    pub run_at: &'a Path,
}

/// A case's runs from a `cpl-harness --all` worker, which reads std once and compiles each case
/// it is given against it, then runs every form in turn, each within what its limit leaves
/// after the compile, as a process of its own would. A run it did not finish (a crash, the
/// limit) ends the worker and is run again alone, so sharing never changes what a run gives.
/// The tool tests use a separate worker with [`TOOL_LIMIT`]. Other custom limits run alone.
pub struct Forms<'a> {
    pub dir: PathBuf,
    pub path: &'a Path,
    pub input: &'a [u8],
    pub limit: Duration,
    /// What the compile printed when it rejected or refused the case.
    pub compiled: Ran,
}

/// A `cpl-harness --all` process and its `done` lines.
pub struct Worker {
    pub child: std::process::Child,
    pub ask: std::process::ChildStdin,
    pub done: std::sync::mpsc::Receiver<String>,
    pub limit: Duration,
}

impl Worker {
    /// A worker that reuses kept runs under `key` (`CPL_NEXT_KEEP`), or runs every case if none.
    pub fn keeping(limit: Duration, key: Option<&str>) -> Worker {
        let root = cfg().root.join("target/cpl-driver/kept");
        let kept = key.map(|key| {
            [
                "--keep".into(),
                root.display().to_string(),
                "--key".into(),
                key.into(),
            ]
        });
        Worker::with_args(limit, &kept.unwrap_or_default())
    }

    /// A worker given `extra` flags, such as `--std DIR`.
    pub fn with_args(limit: Duration, extra: &[String]) -> Worker {
        // Traced runs cost about five untraced ones each; only a full run compares their streams.
        let mut child = Command::new(&cfg().bin)
            .args(cfg().cxx.then_some("--trace"))
            .args(["--all", "--within", &limit.as_millis().to_string()])
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("cpl-harness starts");
        let ask = child.stdin.take().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let (said, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufRead::lines(out).map_while(Result::ok) {
                if said.send(line).is_err() {
                    break;
                }
            }
        });
        Worker {
            child,
            ask,
            done,
            limit,
        }
    }

    /// How it ended the case: its three runs stop themselves, a compile is given the rest of
    /// the four limits a process of its own had. A case past one limit is named on the
    /// terminal as it happens, so a hang shows at its case, not as a slow run.
    pub fn finished(&mut self, path: &Path, dir: &Path) -> Ended {
        use std::sync::mpsc::RecvTimeoutError::Timeout;
        let judge = judge(path).unwrap_or_default();
        if writeln!(self.ask, "{}\t{}\t{judge}", path.display(), dir.display()).is_err() {
            return Ended::Died;
        }
        let got = match self.done.recv_timeout(self.limit) {
            Err(Timeout) => {
                say(&format!(
                    "slow: {} still going after {:?}",
                    path.display(),
                    self.limit
                ));
                // The oracle's watchdogs end every run and traced run; this is for a hang past
                // them: three runs, then three traced runs at four runs' budget each.
                self.done.recv_timeout(15 * self.limit)
            }
            got => got,
        };
        match got {
            Ok(l) if l == "done" => Ended::Done,
            Err(Timeout) => {
                say(&format!(
                    "stuck: {} stopped at {:?}",
                    path.display(),
                    4 * self.limit
                ));
                Ended::Stuck
            }
            _ => Ended::Died,
        }
    }
}

/// How a worker ended a case: a crash's runs are run again alone, so sharing never changes
/// what a run gives; a case past every limit is a timeout, run no more.
pub enum Ended {
    Done,
    Died,
    Stuck,
}

/// What the terminal says of a case its worker's watchdog stopped: the `timeout` file names
/// whether the compile or a run passed the limit.
pub fn timed_out(path: &Path, stage: &str) -> String {
    let what = if stage == "compile" {
        "compiled"
    } else {
        "ran"
    };
    format!("timeout: {} {what} past {LIMIT:?}", path.display())
}

/// A line on the terminal now, past the test harness's capture, for a run that is going wrong.
pub fn say(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The cases, by a hash of their text, whose debug compile linked an instance holding an
/// error type (`Compiled::error_typed`).
/// `CPL_NEXT_KEEP`'s key for kept runs: the runtime crates' sources (`runtime_key`).
pub static KEEP: std::sync::LazyLock<Option<String>> =
    std::sync::LazyLock::new(|| cfg().keep.then(runtime_key));

/// The cases a kept run answered, by a hash of their text, as [`ERROR_TYPED`] holds them.
pub static KEPT: std::sync::Mutex<std::collections::BTreeSet<u64>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// A hash of every source a run reads besides the program's own code: the interpreter, the
/// engine, the IR they share, the oracle and its CLI, and the lock file.
pub fn runtime_key() -> String {
    pub fn walk(at: &Path, files: &mut Vec<PathBuf>) {
        match std::fs::read_dir(at) {
            Ok(entries) => (entries.flatten()).for_each(|e| walk(&e.path(), files)),
            Err(_) => files.push(at.to_path_buf()),
        }
    }
    let here = cfg().root.clone();
    let mut files = Vec::new();
    for part in [
        "crates/cpl-interp",
        "crates/cpl-engine",
        "crates/cpl-ir",
        "crates/cpl-cases-bin/src/bin",
        "Cargo.lock",
    ] {
        walk(&here.join(part), &mut files);
    }
    files.sort();
    let mut text = Vec::new();
    for f in files {
        text.extend(
            f.strip_prefix(&here)
                .unwrap_or(&f)
                .to_string_lossy()
                .bytes(),
        );
        text.extend(std::fs::read(&f).unwrap_or_default());
    }
    format!("{:016x}", fnv(&text))
}

/// The worker's file holding a compile's wall time in ms (check bench.corpus-front); `cpl-harness`,
/// which cannot depend on this crate, writes it by this name.
pub const FRONT_MS: &str = "front.ms";

/// The worker's files that time the host, not the case: each holds a count of ms, and two runs
/// of one case differ in them, so no comparison of runs reads them.
pub const HOST_TIMING: &[&str] = &[FRONT_MS];

pub static ERROR_TYPED: std::sync::Mutex<std::collections::BTreeSet<u64>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Each case its worker compiled against a warm std, with the compile's time in ms from the
/// worker's `front.ms` (check bench.corpus-front): [`LIMIT`]'s for a compile the watchdog
/// stopped, `None` when the worker died with neither. A kept run's is not this compile's, so
/// kept runs have no entry.
pub static FRONT: std::sync::Mutex<BTreeMap<PathBuf, Option<u64>>> =
    std::sync::Mutex::new(BTreeMap::new());

/// Each compiled case's counts, from its worker's `counts` (check counter.instances).
pub static COUNTS: std::sync::Mutex<BTreeMap<PathBuf, crate::counts::Counts>> =
    std::sync::Mutex::new(BTreeMap::new());

thread_local! {
    static WORKER: std::cell::RefCell<Option<Worker>> = const { std::cell::RefCell::new(None) };
    static TOOL_WORKER: std::cell::RefCell<Option<Worker>> = const { std::cell::RefCell::new(None) };
}

/// Each worker request needs an empty directory, even after a killed run's PID is reused.
pub(super) fn forms_dir(input: &[u8]) -> PathBuf {
    let parent = cfg().root.join("target/cpl-driver/forms");
    std::fs::create_dir_all(&parent).expect("the forms directory is made");
    loop {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = parent.join(format!("{}-{n}", std::process::id()));
        match std::fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("{}: {e}", dir.display()),
        }
        crate::artifact::write(dir.join("in"), input).expect("the input is written");
        return dir;
    }
}

impl<'a> Forms<'a> {
    pub fn new(case: CasePaths<'a>, input: &'a [u8], limit: Duration) -> Self {
        let path = case.run_at;
        let dir = forms_dir(input);
        if limit == LIMIT || limit == TOOL_LIMIT {
            // Serial and parallel verdicts must each execute every form, even
            // when a conformance run has enabled reuse of kept results.
            let (worker, key) = if limit == LIMIT {
                (&WORKER, KEEP.as_deref())
            } else {
                (&TOOL_WORKER, None)
            };
            worker.with_borrow_mut(|w| {
                let current = w.get_or_insert_with(|| Worker::keeping(limit, key));
                match current.finished(path, &dir) {
                    Ended::Done => {}
                    Ended::Died => {
                        *w = None;
                        if let Ok(stage) = std::fs::read_to_string(dir.join("timeout")) {
                            say(&timed_out(path, &stage));
                        }
                    }
                    Ended::Stuck => {
                        *w = None;
                        crate::artifact::write(dir.join("timeout"), "")
                            .expect("the timeout is kept");
                    }
                }
            });
        }
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
        match read("kept") {
            Some(_) => {
                KEPT.lock()
                    .unwrap()
                    .insert(fnv(&std::fs::read(path).unwrap_or_default()));
            }
            None if limit == LIMIT => {
                let stopped = read("timeout").is_some_and(|t| t == "compile");
                let ms = (read(FRONT_MS).and_then(|t| t.parse().ok()))
                    .or_else(|| stopped.then(|| LIMIT.as_millis() as u64));
                FRONT
                    .lock()
                    .unwrap()
                    .insert(case.original.to_path_buf(), ms);
            }
            None => {}
        }
        if let Some(c) = read("counts").and_then(|t| crate::counts::of_worker(&t)) {
            COUNTS
                .lock()
                .unwrap()
                .insert(case.original.to_path_buf(), c);
        }
        if read("error-typed").is_some_and(|t| !t.is_empty()) {
            let text = std::fs::read(path).unwrap_or_default();
            ERROR_TYPED.lock().unwrap().insert(fnv(&text));
        }
        let compiled = Ran {
            status: read("compiled.code").and_then(|c| c.parse().ok()),
            stdout: read("compiled.out").unwrap_or_default(),
            stderr: String::new(),
        };
        Forms {
            dir,
            path,
            input,
            limit,
            compiled,
        }
    }

    pub fn read(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(name)).ok()
    }

    pub fn form(&self, name: &str, flags: &[&str]) -> Ran {
        let kept = |x: &str| self.read(&format!("{name}.{x}"));
        match (kept("code"), kept("out"), kept("err")) {
            // A form the worker finished before its watchdog stopped the case keeps its answer:
            // a raw run that reached the depth cap is too deep however late a later form ran.
            (Some(code), Some(stdout), Some(stderr)) => Ran {
                status: code.parse().ok(),
                stdout,
                stderr,
            },
            // The watchdog stopped the case at its limit: every form left timed out.
            _ if self.read("timeout").is_some() => Ran {
                status: None,
                stdout: String::new(),
                stderr: String::new(),
            },
            _ => next(self.path, flags, self.input, self.limit),
        }
    }

    /// The event stream of form `name` (run alone with `flag`) traced, or `None` when the
    /// traced runs passed the budget the worker gives them: then no stream is compared.
    pub fn events(&self, name: &str, flag: &str) -> Option<String> {
        match self.read(&format!("{name}.events")) {
            Some(events) => Some(events),
            None if self.read("events.timeout").is_some() => None,
            None => Some(next(self.path, &[flag, "--trace"], self.input, self.limit).stderr),
        }
    }

    /// The raw run, or the compile's diagnostics when it rejected or refused the case.
    pub fn raw(&self) -> Ran {
        match self.compiled.status {
            Some(1 | 4) if self.read("raw.code").is_none() => Ran {
                status: self.compiled.status,
                stdout: self.compiled.stdout.clone(),
                stderr: self.compiled.stderr.clone(),
            },
            _ => self.form("raw", &["--raw", "--json"]),
        }
    }

    pub fn cpp(&self) -> String {
        match self.read("c++") {
            Some(cpp) => cpp,
            None => next(self.path, &["--cpp"], b"", self.limit).stdout,
        }
    }

    /// The C++ of the file's `@interactor`, when it has one (R06.4.3).
    pub fn judge_cpp(&self) -> Option<String> {
        self.read("judge.c++")
    }
}

impl Drop for Forms<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn a_timeout_names_the_stage_that_passed_the_limit() {
        let case = Path::new("a.cp");
        assert!(super::timed_out(case, "compile").contains("a.cp compiled past"));
        assert!(super::timed_out(case, "run").contains("a.cp ran past"));
    }
}
