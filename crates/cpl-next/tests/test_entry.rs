//! Each `@test` fn of a spec conformance case, built as a test (R06.4.17), ends and prints
//! alike on cpl-next's reference interpreter, its engine and its C++, and as cpl-facade's run of
//! the same test does.

#[path = "../../cpl-cli/tests/support/cxx.rs"]
mod cxx;

use cpl_conform::conformance::{discover, parse_header, Expect};
use cpl_next::facade::{Entry, Session, Snapshot, World};
use cpl_next::Form;
use std::path::Path;
use std::time::Duration;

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
fn every_test_fn_runs_alike_on_each_runner_and_as_cpl_facade_runs_it() {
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
        let mut old = cpl_facade::Session::open(cpl_facade::Snapshot::new(World::Disk));
        old.set_file(&path, &text);
        let Some(roles) = old.roles(&path) else {
            continue;
        };
        let snapshot = Snapshot::new(World::Disk).with_file(&path, &text);
        let new = Session::open(snapshot);
        for name in roles.tests() {
            let at = format!("{}::{name}", case.id);
            let job = cpl_facade::Job::of(cpl_facade::Root::Test(name.clone()));
            let Ok(p) = old.program(&path, &job) else {
                failures.push(format!("{at}: cpl-facade rejects it"));
                continue;
            };
            let Some((out, ran)) = cpl_facade::run_for(&p, &[], Duration::from_secs(10)) else {
                failures.push(format!("{at}: cpl-facade's run is still going after 10 s"));
                continue;
            };
            let want: Ran = (ran.is_ok(), String::from_utf8_lossy(&out).into_owned());
            let p = match new.program(&path, &Entry::Test(name.clone())) {
                Ok(p) => p,
                // A refusal is listed with the case's program build (tests/refused.tsv).
                Err(ds) if ds.iter().any(|d| d.is_refusal()) => continue,
                Err(ds) => {
                    let codes: Vec<_> = ds.iter().map(|d| d.diagnostic().code.0).collect();
                    failures.push(format!("{at}: cpl-next rejects it: {codes:?}"));
                    continue;
                }
            };
            seen += 1;
            let (form, fs) = p.form(Form::Raw);
            let raw = cpl_next_interp::run(form, fs, p.input(""))
                .ok()
                .map(|o| (o.trap.is_none(), o.output));
            let engine = p.run("");
            let ran = [
                ("the reference interpreter", raw),
                ("the engine", Some((engine.trap.is_none(), engine.output))),
                ("the C++", Some(compiled_and_run(&p.cpp()))),
            ];
            for (runner, got) in ran {
                if got.as_ref() != Some(&want) {
                    failures.push(format!("{at}: {runner} gives {got:?}, cpl-facade {want:?}"));
                }
            }
        }
    }
    assert!(
        seen > 0,
        "no conformance case has a `@test` fn cpl-next builds"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
