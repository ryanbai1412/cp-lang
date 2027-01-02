//! Each `@test` fn of a spec conformance case, built as a test (R06.4.17), ends and prints
//! alike on the engine and the C++ as on the reference interpreter.

use cpl_cases::run::cxx;

use cpl_api::dev::{file_roots, Build, Entry, Root};
use cpl_api::{Change, FileId, Workspace};
use cpl_cases::{discover, parse_header, Expect};
use cpl_driver::Form;
use std::path::Path;

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Whether a test ran to its end, and what it printed.
type Ran = (bool, String);

fn compiled_and_run(cpp: &str) -> Ran {
    let flags = ["-std=c++17", "-O1", "-w", "-x", "c++"];
    let (bin, _) = cxx::build(cpp.as_bytes(), &flags).expect("g++ builds it");
    let o = std::process::Command::new(bin)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the test runs");
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
    )
}

#[test]
fn every_test_fn_runs_alike_on_each_runner() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.parent().and_then(Path::parent).unwrap();
    let (mut seen, mut failures) = (0, Vec::new());
    for case in discover(root, None) {
        let Ok(text) = std::fs::read_to_string(&case.path) else {
            continue;
        };
        let decided = matches!(parse_header(&text), Ok(Expect::Diag { .. }));
        if decided || !text.contains("@test") {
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
        let tests = file_roots(&text).into_iter().filter_map(|r| match r {
            Root::Test(name) => Some(name),
            _ => None,
        });
        for name in tests {
            let at = format!("{}::{name}", case.id);
            let p = match snapshot
                .build(&file, &Build::of(Entry::Test(name.clone())))
                .unwrap()
            {
                Ok(p) => p,
                // A refusal is listed with the case's program build (tests/refused.tsv).
                Err(ds) if ds.iter().any(|d| d.is_refusal()) => continue,
                Err(ds) => {
                    let codes: Vec<_> = ds.iter().map(|d| d.diagnostic().code.0).collect();
                    failures.push(format!("{at}: the compiler rejects it: {codes:?}"));
                    continue;
                }
            };
            seen += 1;
            let (form, fs) = p.form(Form::Raw);
            let raw = cpl_interp::run(form, fs, p.input(""))
                .ok()
                .map(|o| (o.trap.is_none(), o.output));
            let engine = p.run("");
            let Some(want) = raw else {
                failures.push(format!("{at}: the reference interpreter fails it"));
                continue;
            };
            let ran = [
                ("the engine", Some((engine.trap.is_none(), engine.output))),
                ("the C++", Some(compiled_and_run(&p.cpp().unwrap()))),
            ];
            for (runner, got) in ran {
                if got.as_ref() != Some(&want) {
                    failures.push(format!(
                        "{at}: {runner} gives {got:?}, the reference interpreter {want:?}"
                    ));
                }
            }
        }
    }
    assert!(
        seen > 0,
        "no conformance case has a `@test` fn the compiler builds"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
