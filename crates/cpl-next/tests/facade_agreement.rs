//! Contract 9 has one facade (blind-audit refactor #5). Each query cpl-facade and cpl-next's
//! facade both answer is asked of both on every spec conformance case. Each answer they give
//! differently is a row of `tests/facade-disagreements.tsv`: the case, the query, both answers,
//! the owner and why. A row where cpl-next gives the answer the case expects belongs to the old
//! facade (`old`, `old wrong`) and does not count. Every other row counts in
//! `facade_disagreements`, which must reach 0 before cpl-next answers for cpl-facade. The
//! owner is the lane of the cpl-next layer behind the differing answer (coordinator,
//! 2026-11-28). A query joins the list in the commit that gives both facades its signature.

#[path = "support/shard.rs"]
mod shard;

use cpl_conform::conformance::{discover, header_values, parse_header, Expect};
use cpl_diag::{LineIndex, Severity};
use cpl_next::facade::{Entry, Layer, Session, Snapshot, World};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// How long one facade may take over one case before the case is recorded as timing out.
const LIMIT: Duration = Duration::from_secs(30);
const QUERIES: [(&str, Layer); 2] = [
    ("diagnostics(Typed)", Layer::Typed),
    ("diagnostics(Program)", Layer::Program),
];
/// Each `@test` fn of the case built as a test (R06.4.17) and run on empty input: the errors
/// that stop the build, or how the run ended and what it printed, a line 0 per test.
const TESTS: &str = "program(Test)";

/// A query's errors as (code, line from 1); `Err` when the facade panicked.
type Answer = Result<BTreeSet<(String, u32)>, ()>;

struct Case {
    id: String,
    path: String,
    text: String,
}

enum Said {
    /// cpl-next's facade started on the case (the old one's process keeps its own time).
    Started(usize),
    Done(usize, Vec<String>),
}

/// The lane that owns a cpl-next layer (coordinator, 2026-11-28); syntax is J's lossless tree.
fn lane(stage: &str) -> &'static str {
    match stage {
        "decls" => "C",
        "syntax" | "check" => "J",
        "own" => "F",
        "lower" => "H",
        "link" => "D",
        _ => "E",
    }
}

fn errors(text: &str, said: Vec<cpl_diag::Diagnostic>) -> BTreeSet<(String, u32)> {
    let lines = LineIndex::new(text);
    (said.into_iter())
        .filter(|d| matches!(d.severity, Severity::Error))
        .map(|d| (d.code.0.to_string(), lines.line_of(d.span.start) + 1))
        .collect()
}

/// How test `t`'s run ended and what it printed, as a line-0 answer.
fn ran(t: &str, run: Option<(bool, String)>) -> (String, u32) {
    let said = match run {
        Some((true, out)) => format!("ok {out:?}"),
        Some((false, out)) => format!("trap {out:?}"),
        None => "still running".into(),
    };
    (format!("{t}: {said}"), 0)
}

fn caught(f: impl FnOnce() -> BTreeSet<(String, u32)>) -> Answer {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|_| ())
}

/// The errors the case's header asks for: none for a run or a lint, else its one error.
fn expected(text: &str) -> Option<BTreeSet<(String, u32)>> {
    Some(match parse_header(text).ok()? {
        Expect::Diag { code, line } if !code.starts_with('L') => {
            BTreeSet::from([(code, line as u32)])
        }
        _ => BTreeSet::new(),
    })
}

/// Whether `a` is what the case asks of the query; `None` when the case does not decide it
/// (a typed-layer answer without an error the whole program reports). A test's run is on spec
/// however it ends; its build is as the case's program's is.
fn on_spec(layer: Option<Layer>, a: &Answer, e: &Option<BTreeSet<(String, u32)>>) -> Option<bool> {
    let (Ok(a), Some(e)) = (a, e) else {
        return a.as_ref().err().map(|_| false);
    };
    if layer.is_none() && e.is_empty() {
        Some(a.iter().all(|(_, line)| *line == 0))
    } else if e.is_empty() {
        Some(a.is_empty())
    } else if e.is_subset(a) {
        Some(true)
    } else {
        (layer != Some(Layer::Typed)).then_some(false)
    }
}

fn shown(a: &Answer) -> String {
    match a {
        Err(()) => "panic".into(),
        Ok(a) if a.is_empty() => "-".into(),
        Ok(a) => (a.iter().map(|(c, l)| match l {
            0 => c.clone(),
            l => format!("{c}@{l}"),
        }))
        .collect::<Vec<_>>()
        .join(" "),
    }
}

fn rows(
    case: &Case,
    olds: &[Answer],
    news: &[Answer],
    stages: &[(String, &'static str)],
) -> Vec<String> {
    let want = expected(&case.text);
    let mut out = Vec::new();
    let queries = (QUERIES.iter().map(|(q, l)| (*q, Some(*l)))).chain([(TESTS, None)]);
    for (((q, layer), old), new) in queries.zip(olds).zip(news) {
        if old == new {
            continue;
        }
        let (o, n) = (on_spec(layer, old, &want), on_spec(layer, new, &want));
        let (owner, why) = if n == Some(true) && o != Some(true) {
            ("old", "old wrong")
        } else {
            let why = match (o, n) {
                (Some(true), Some(true)) => "undecided",
                (Some(true), _) => "next wrong",
                (Some(false), Some(false)) => "both wrong",
                _ => "undecided",
            };
            let extra = |c: &str| {
                old.as_ref()
                    .map_or(true, |o| !o.iter().any(|(k, _)| k == c))
            };
            let owner = match new {
                Err(()) => "E",
                Ok(n) => (n.iter())
                    .filter(|(c, _)| extra(c))
                    .find_map(|(c, _)| stages.iter().find(|(k, _)| k == c).map(|(_, l)| *l))
                    .unwrap_or("J"),
            };
            (owner, why)
        };
        out.push(format!(
            "{}\t{q}\t{}\t{}\t{owner}\t{why}",
            case.id,
            shown(old),
            shown(new)
        ));
    }
    out
}

/// What the old facade answers on the case at `path`: each query's answer and the case's tests.
fn old_answers(
    old: &mut cpl_facade::Session,
    path: &str,
    text: &str,
) -> (Vec<Answer>, Vec<String>) {
    old.set_file(path, text);
    let mut olds: Vec<Answer> = (QUERIES.iter())
        .map(|(_, l)| caught(|| errors(text, old.diagnostics(path, *l))))
        .collect();
    let tests = (old.roles(path)).map_or_else(Vec::new, |r| r.tests());
    olds.push(caught(|| {
        (tests.iter())
            .flat_map(|t| {
                let job = cpl_facade::Job::of(cpl_facade::Root::Test(t.clone()));
                match old.program(path, &job) {
                    Err(ds) => errors(text, ds),
                    Ok(p) => BTreeSet::from([ran(
                        t,
                        cpl_facade::run_for(&p, &[], LIMIT).map(|(out, end)| {
                            (end.is_ok(), String::from_utf8_lossy(&out).into_owned())
                        }),
                    )]),
                }
            })
            .collect()
    }));
    old.remove_file(path);
    (olds, tests)
}

/// Marks the child's answer lines among what the test harness prints.
const ANSWER: &str = "\x1eold-facade ";

/// The old facade in a process of its own (`old_facade_answers_cases_on_stdin`): a stack
/// overflow in the frozen pipeline aborts, and in this process it would end the whole test.
struct OldFacade {
    child: Child,
    ask: ChildStdin,
    said: mpsc::Receiver<String>,
}

impl OldFacade {
    fn start() -> OldFacade {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "old_facade_answers_cases_on_stdin",
                "--exact",
                "--nocapture",
                "-q",
            ])
            .env(cpl_env::FACADE_OLD_CHILD.name(), "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the old facade's process starts");
        let (ask, out) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (tx, said) = mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(answer) = line.strip_prefix(ANSWER) {
                    let _ = tx.send(answer.to_string());
                }
            }
        });
        OldFacade { child, ask, said }
    }

    /// The old facade's answers on `path`, or how its process failed to give them; a failed
    /// process is replaced.
    fn answers(&mut self, path: &str) -> Result<(Vec<Answer>, Vec<String>), &'static str> {
        let sent = writeln!(self.ask, "{path}").and_then(|_| self.ask.flush());
        let got = sent.ok().map(|_| self.said.recv_timeout(LIMIT));
        let failed = match got {
            Some(Ok(answer)) => return Ok(decode(&answer)),
            Some(Err(mpsc::RecvTimeoutError::Timeout)) => "timeout",
            _ => "crash",
        };
        let _ = self.child.kill();
        let _ = self.child.wait();
        *self = OldFacade::start();
        Err(failed)
    }
}

impl Drop for OldFacade {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn encode((answers, tests): &(Vec<Answer>, Vec<String>)) -> String {
    use cpl_json::Value;
    let answer = |a: &Answer| match a {
        Err(()) => Value::Null,
        Ok(a) => Value::Array(
            a.iter()
                .map(|(c, l)| vec![c.as_str().into(), (*l).into()].into())
                .collect(),
        ),
    };
    let tests = tests
        .iter()
        .map(|t| t.as_str().into())
        .collect::<Vec<Value>>();
    cpl_json::to_string(&cpl_json::obj([
        (
            "answers",
            Value::Array(answers.iter().map(answer).collect()),
        ),
        ("tests", tests.into()),
    ]))
}

fn decode(line: &str) -> (Vec<Answer>, Vec<String>) {
    let v = cpl_json::parse(line).expect("the old facade's answer is JSON");
    let pair = |p: &cpl_json::Value| {
        let p = p.as_array().unwrap();
        (p[0].as_str().unwrap().to_string(), p[1].as_u32().unwrap())
    };
    let answers = (v.at(&["answers"]).as_array().unwrap().iter())
        .map(|a| a.as_array().map(|a| a.iter().map(pair).collect()).ok_or(()))
        .collect();
    let tests = (v.at(&["tests"]).as_array().unwrap().iter())
        .map(|t| t.as_str().unwrap().to_string())
        .collect();
    (answers, tests)
}

/// The process `OldFacade` starts: for each case path on stdin, one line of the old facade's
/// answers. Run any other way, it does nothing.
#[test]
fn old_facade_answers_cases_on_stdin() {
    if !cpl_env::FACADE_OLD_CHILD.is_set() {
        return;
    }
    let mut old = cpl_facade::Session::open(cpl_facade::Snapshot::new(World::Disk));
    let mut out = std::io::stdout().lock();
    for path in std::io::stdin().lock().lines().map_while(Result::ok) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let answered = old_answers(&mut old, &path, &text);
        writeln!(out, "{ANSWER}{}", encode(&answered)).unwrap();
        out.flush().unwrap();
    }
}

fn worker(
    cases: Arc<Vec<Case>>,
    snapshot: Snapshot,
    next: Arc<AtomicUsize>,
    tx: mpsc::Sender<Said>,
) {
    let mut old = OldFacade::start();
    let new = Session::open(snapshot);
    loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(case) = cases.get(i) else {
            return;
        };
        let (olds, tests) = match old.answers(&case.path) {
            Ok(answered) => answered,
            Err(failed) => {
                let row = format!("{}\t*\t{failed}\t?\told\told {failed}", case.id);
                let _ = tx.send(Said::Done(i, vec![row]));
                continue;
            }
        };
        let _ = tx.send(Said::Started(i));
        let mut news: Vec<Answer> = (QUERIES.iter())
            .map(|(_, l)| caught(|| errors(&case.text, new.diagnostics(&case.path, *l))))
            .collect();
        news.push(caught(|| {
            (tests.iter())
                .flat_map(|t| match new.program(&case.path, &Entry::Test(t.clone())) {
                    Err(ds) => errors(&case.text, ds.iter().map(|d| d.diagnostic()).collect()),
                    Ok(p) => {
                        let o = p.run("");
                        BTreeSet::from([ran(t, Some((o.trap.is_none(), o.output)))])
                    }
                })
                .collect()
        }));
        let stages = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            match new.program(&case.path, &Entry::Program) {
                Err(all) => (all.iter())
                    .map(|d| (d.diagnostic().code.0.to_string(), lane(d.stage.name())))
                    .collect(),
                Ok(_) => Vec::new(),
            }
        }))
        .unwrap_or_default();
        let _ = tx.send(Said::Done(i, rows(case, &olds, &news, &stages)));
    }
}

#[test]
fn both_facades_answer_every_case_alike() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.parent().and_then(Path::parent).unwrap();
    let shard = cpl_env::NEXT_SHARD.text().map(|s| shard::shard_spec(&s));
    // CPL_NEXT_CASES: exactly the ids its file lists, as in programs.rs (a bisect's quick loop).
    let listed: Option<HashSet<String>> = cpl_env::NEXT_CASES.text().map(|f| {
        let ids = std::fs::read_to_string(&f).unwrap_or_else(|e| panic!("CPL_NEXT_CASES={f}: {e}"));
        ids.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect()
    });
    let mine = |id: &str| {
        shard.is_none_or(|(i, n)| shard::in_shard(id, i, n))
            && listed.as_ref().is_none_or(|l| l.contains(id))
    };
    let cases: Vec<Case> = (discover(root, None).into_iter())
        .filter(|c| mine(&c.id))
        .filter_map(|c| {
            let text = std::fs::read_to_string(&c.path).ok()?;
            // A case only cpl-next runs has no old answer to agree with (cpl-conform's routing).
            if header_values(&text, "engines:").contains(&"next") {
                return None;
            }
            Some(Case {
                id: c.id,
                path: c.path.to_string_lossy().into_owned(),
                text,
            })
        })
        .collect();
    let snapshot = (cases.iter()).fold(Snapshot::new(World::Disk), |s, c| {
        s.with_file(&c.path, &c.text)
    });
    let cases = Arc::new(cases);
    let next = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel();
    let spawn = || {
        let (c, s, n, t) = (cases.clone(), snapshot.clone(), next.clone(), tx.clone());
        std::thread::spawn(move || worker(c, s, n, t));
    };
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    (0..threads).for_each(|_| spawn());
    let (mut found, mut busy, mut late) = (Vec::new(), HashMap::new(), HashSet::new());
    let mut settled = 0;
    while settled < cases.len() {
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(Said::Started(i)) if !late.contains(&i) => {
                busy.insert(i, Instant::now());
            }
            Ok(Said::Done(i, rows)) if !late.contains(&i) => {
                busy.remove(&i);
                found.extend(rows);
                settled += 1;
            }
            _ => {}
        }
        // A facade stuck on a case keeps its thread; the case is recorded and a fresh worker
        // takes its place.
        let stuck: Vec<usize> = (busy.iter())
            .filter(|(_, t)| t.elapsed() > LIMIT)
            .map(|(i, _)| *i)
            .collect();
        for i in stuck {
            busy.remove(&i);
            found.push(format!("{}\t*\t?\ttimeout\tE\tnext timeout", cases[i].id));
            late.insert(i);
            settled += 1;
            spawn();
        }
    }
    found.sort();
    let found: String = found.iter().map(|r| format!("{r}\n")).collect();
    let out = root.join(match shard {
        Some((i, n)) => format!("target/cpl-next/shard-{i}-of-{n}"),
        None if listed.is_some() => "target/cpl-next/cases".to_string(),
        None => "target/cpl-next".to_string(),
    });
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("facade-disagreements.tsv"), &found).unwrap();
    let listed =
        std::fs::read_to_string(here.join("tests/facade-disagreements.tsv")).unwrap_or_default();
    let in_mine = |r: &&str| mine(r.split('\t').next().unwrap_or_default());
    let was: HashSet<&str> = listed.lines().filter(in_mine).collect();
    let now: HashSet<&str> = found.lines().collect();
    let mut moved: Vec<String> = (now.difference(&was).map(|r| format!("+ {r}")))
        .chain(was.difference(&now).map(|r| format!("- {r}")))
        .collect();
    moved.sort();
    assert!(
        moved.is_empty(),
        "the facades' disagreements moved (copy the found list under target/cpl-next/ over \
         tests/facade-disagreements.tsv once a fix explains each):\n{}",
        moved.join("\n")
    );
}
