//! Each spec conformance case with an `@interactor`, run against it (R06.4.3), prints what the
//! case says and ends alike on cpl-driver's reference interpreter, its engine and its C++: the
//! judge built as C++ too, given the hidden test as a file and the solution on stdin.

use cpl_cases::run::cxx;

use cpl_api::dev::{Build, Entry, Program};
use cpl_api::{Change, FileId, Workspace};
use cpl_cases::{discover, header_input, parse_header, Expect};
use cpl_driver::Form;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// What the solution printed, and whether both sides ran to their end.
type Ran = (String, bool);

fn built(cpp: &str) -> PathBuf {
    let flags = ["-std=c++17", "-O1", "-w", "-x", "c++"];
    cxx::build(cpp.as_bytes(), &flags).expect("g++ builds it").0
}

/// The solution's binary against the judge's, which reads the hidden test from `hidden`.
fn cpp_ran(solution: &Path, judge: &Path, hidden: &Path) -> Ran {
    let mut j = (Command::new(judge).arg(hidden))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the judge runs");
    let mut s = (Command::new(solution))
        .stdin(Stdio::from(j.stdout.take().unwrap()))
        .stdout(Stdio::piped())
        .spawn()
        .expect("the solution runs");
    let (mut to_judge, mut from) = (j.stdin.take().unwrap(), s.stdout.take().unwrap());
    let (mut printed, mut b) = (Vec::new(), [0u8; 4096]);
    while let Ok(n @ 1..) = from.read(&mut b) {
        printed.extend_from_slice(&b[..n]);
        let _ = to_judge.write_all(&b[..n]).and_then(|()| to_judge.flush());
    }
    drop(to_judge);
    let ended = |c: &mut std::process::Child| c.wait().is_ok_and(|e| e.success());
    let both = ended(&mut s) & ended(&mut j);
    (String::from_utf8_lossy(&printed).into_owned(), both)
}

/// The solution against the judge, each side run by `run`.
fn ran(
    solution: &Program,
    judge: &Program,
    hidden: &[u8],
    run: &(dyn Fn(&Program, cpl_ir::run::RunInput) -> cpl_driver::Outcome + Sync),
) -> Ran {
    let echo = Box::new(std::io::sink());
    let r =
        cpl_driver::interact::judged(solution, judge, hidden, echo, run).expect("both sides run");
    let both = r.solution.trap.is_none() && r.judge.trap.is_none();
    (r.solution.output, both)
}

#[test]
fn every_interactor_runs_alike_on_each_runner_and_as_its_case_says() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.parent().and_then(Path::parent).unwrap();
    let scratch = root.join("target/cpl-driver/scratch/interactor");
    std::fs::create_dir_all(&scratch).unwrap();
    let (mut seen, mut failures) = (0, Vec::new());
    for case in discover(root, None) {
        let Ok(text) = std::fs::read_to_string(&case.path) else {
            continue;
        };
        let want: Ran = match parse_header(&text) {
            Ok(Expect::OkOutput(out)) => (out, true),
            Ok(Expect::Ok) => (String::new(), true),
            _ => continue,
        };
        if !text.contains("@interactor") {
            continue;
        }
        let path = case.path.to_string_lossy().into_owned();
        let mut ws = Workspace::disk();
        let file = FileId::new(&path);
        let set = Change::SetText {
            file: file.clone(),
            text: text.as_str().into(),
        };
        ws.apply(vec![set]);
        let snapshot = ws.snapshot();
        let Some(name) = cpl_api::dev::interactor(&text) else {
            failures.push(format!("{}: no `@interactor` found", case.id));
            continue;
        };
        let (solution, judge) = match (
            snapshot.build(&file, &Build::default()).unwrap(),
            snapshot
                .build(&file, &Build::of(Entry::Interactor(name)))
                .unwrap(),
        ) {
            (Ok(s), Ok(j)) => (s, j),
            // A refusal is listed with the case's program build (tests/refused.tsv).
            (Err(ds), _) | (_, Err(ds)) if ds.iter().any(|d| d.is_refusal()) => continue,
            (Err(ds), _) | (_, Err(ds)) => {
                let codes: Vec<_> = ds.iter().map(|d| d.diagnostic().code.0).collect();
                failures.push(format!("{}: the compiler rejects it: {codes:?}", case.id));
                continue;
            }
        };
        seen += 1;
        let hidden = header_input(&text);
        let at = scratch.join(format!("{seen}.in"));
        std::fs::write(&at, &hidden).unwrap();
        let interp = |p: &Program, i| {
            let (form, fs) = p.form(Form::Raw);
            cpl_interp::run(form, fs, i).expect("within the interpreter's depth")
        };
        let runs = [
            (
                "the reference interpreter",
                ran(&solution, &judge, &hidden, &interp),
            ),
            (
                "the engine",
                ran(&solution, &judge, &hidden, &|p, i| p.run_on(i)),
            ),
            (
                "the C++",
                cpp_ran(
                    &built(&solution.cpp().unwrap()),
                    &built(&judge.cpp().unwrap()),
                    &at,
                ),
            ),
        ];
        // A case's `output` leaves out the newline its last line ends with.
        let line = |(out, ended): &Ran| (out.strip_suffix('\n').unwrap_or(out).to_string(), *ended);
        for (runner, got) in runs {
            if line(&got) != want {
                failures.push(format!(
                    "{}: {runner} gives {got:?}, the case {want:?}",
                    case.id
                ));
            }
        }
    }
    assert!(
        seen > 0,
        "no conformance case has an `@interactor` the compiler builds"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The checker and the lowering know the `Interactor` only as std's `@role(interactor)` struct
/// and its fns as ordinary calls: no code in them names it or them (decision 727).
#[test]
fn no_check_or_lower_code_knows_the_interactor_by_name() {
    fn scan(dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
            let p = e.path();
            if p.is_dir() {
                scan(&p, out);
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                for n in ["\"Interactor\"", "\"send\"", "\"recv\"", "\"swap_input\""] {
                    if code.contains(n) {
                        out.push(format!("{}:{}: {n}", p.display(), i + 1));
                    }
                }
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for c in ["cpl-check", "cpl-lower"] {
        scan(&crates.join(c).join("src"), &mut found);
    }
    assert!(found.is_empty(), "{found:#?}");
}
