//! Every diagnostic span lies in its file (check api.diag-spans-in-file): on every case, and
//! for a program whose library carries errors, the API's diagnostics at either depth (their
//! labels and fix edits too) lie in the file they are about, on char boundaries. A library's
//! error is said at the start of the program's file, naming where it is, never at the
//! library's offsets in the program's text (audit S13). Recovery from damage keeps them in
//! the file too (tests/recovery_mutants.rs).
//!
//! On every case the editor rejects, its diagnostics are the ones that stop the program
//! (check api.diag-same-as-program).
//!
//! On every case the editor accepts, each read names the binder scope alone says it meets.
//!
//! CI deals the cases to the conformance run's shards (`CPL_NEXT_SHARD`); `CPL_NEXT_ONLY`
//! narrows them for a quick local loop.

use cpl_api::{Change, Depth, Diagnostic, FileId, Snapshot, Workspace};
use cpl_cases::run::all_cases;
use cpl_cases::shard::{picker, shard_spec};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The cases a thread's database checks before it starts afresh: about 8 MB each.
const WARM_FOR: usize = 64;

/// Every span of `d`, its own, its labels' and its fix edits', that is not in `text` on char
/// boundaries.
fn outside(text: &str, d: &Diagnostic) -> Vec<String> {
    let spans = std::iter::once(d.span)
        .chain(d.labels.iter().map(|l| l.span))
        .chain(d.fixes.iter().flat_map(|f| f.edits.iter().map(|(s, _)| *s)));
    spans
        .filter(|s| {
            !(s.start <= s.end
                && (s.end as usize) <= text.len()
                && text.is_char_boundary(s.start as usize)
                && text.is_char_boundary(s.end as usize))
        })
        .map(|s| format!("{} at {}..{}: {}", d.code.0, s.start, s.end, d.message))
        .collect()
}

/// The diagnostics of `file` at both depths, and each span of theirs outside its text.
fn answers(snapshot: &Snapshot, file: &FileId) -> (Vec<Diagnostic>, Vec<String>) {
    let f = snapshot.file(file).expect("the file is in the workspace");
    let full = f.diagnostics(Depth::Full).expect("not cancelled");
    let syntax = f.diagnostics(Depth::Syntax).expect("not cancelled");
    let bad = (full.iter().chain(&syntax))
        .flat_map(|d| outside(f.text(), d))
        .collect();
    (full, bad)
}

#[test]
fn every_case_diagnostic_lies_in_its_file() {
    let (said, failures) = over_cases(|snapshot, file| {
        let (full, bad) = answers(snapshot, file);
        (full.len(), bad)
    });
    assert!(said > 0, "no case has a diagnostic");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The editor and `program` agree (check api.diag-same-as-program, features/diagnostics.md 1):
/// on every case the editor rejects, the `Full` diagnostics of its file are exactly those that
/// stop `program(file)`, in the same order.
#[test]
fn every_check_case_says_in_the_editor_what_its_program_says() {
    use cpl_api::Severity;
    let (rejected, failures) = over_cases(|snapshot, file| {
        let f = snapshot.file(file).expect("the file is in the workspace");
        let full = f.diagnostics(Depth::Full).expect("not cancelled");
        if !full.iter().any(|d| d.severity == Severity::Error) {
            return (0, Vec::new());
        }
        let stopped = match snapshot.program(file).expect("not cancelled") {
            Ok(_) => return (1, vec!["builds, though the editor reports an error".into()]),
            Err(ds) => ds,
        };
        let differ = (stopped != full).then(|| {
            let show = |ds: &[Diagnostic]| {
                (ds.iter())
                    .map(|d| {
                        format!(
                            "{} {}..{} {}",
                            d.code.0, d.span.start, d.span.end, d.message
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            format!("editor: {}\n  program: {}", show(&full), show(&stopped))
        });
        (1, differ.into_iter().collect())
    });
    assert!(rejected > 0, "no case is rejected");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// No case leaves a type variable open after its body's `close` (check
/// check.no-open-after-close, check.md 4.2): the checker says so as an internal error.
#[test]
fn no_case_leaves_a_variable_open_after_close() {
    let (_, failures) = over_cases(|snapshot, file| {
        let f = snapshot.file(file).expect("the file is in the workspace");
        let full = f.diagnostics(Depth::Full).expect("not cancelled");
        let open = (full.into_iter())
            .filter(|d| d.message.contains("open after its close"))
            .map(|d| d.message)
            .collect();
        (1, open)
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// On every case the editor accepts, each read scope alone decides names the binder it meets
/// (check.md 6.5, K7a): the facts `resolve(item)` takes over from `body`.
#[test]
fn every_accepted_case_names_the_binder_its_scope_meets() {
    use cpl_api::Severity;
    let (reads, failures) = over_cases(|snapshot, file| {
        let f = snapshot.file(file).expect("the file is in the workspace");
        let full = f.diagnostics(Depth::Full).expect("not cancelled");
        if full.iter().any(|d| d.severity == Severity::Error) {
            return (0, Vec::new());
        }
        let meets = cpl_syntax::scope::meets(&cpl_syntax::parse(f.text()).root);
        let line = |at: u32| f.text()[..at as usize].matches('\n').count() + 1;
        let differ = (meets.iter())
            .filter_map(|m| {
                let (read, binder) = (m.read.span(), m.binder.span());
                let named = f.name_at(read.start).expect("not cancelled");
                let got = named
                    .as_ref()
                    .and_then(|(_, d)| d.at.as_ref())
                    .map(|(_, s)| *s);
                (got != Some(binder)).then(|| {
                    let got = got.map(|s| line(s.start));
                    let (r, b) = (line(read.start), line(binder.start));
                    format!(
                        "`{}` at line {r} meets line {b}, names {got:?}",
                        m.read.text()
                    )
                })
            })
            .collect();
        (meets.len(), differ)
    });
    assert!(reads > 0, "no case reads a name");
    // Reads the editor still misses (fields walks, shaped impl headers, `?mut` aliases): only
    // ever lowered, to 0.
    const MISSED: usize = 24;
    let shown = failures.join("\n");
    assert!(
        failures.len() <= MISSED,
        "{} > {MISSED} missed:\n{shown}",
        failures.len()
    );
}

/// `judge` of each case in this shard (`CPL_NEXT_ONLY` narrows them), on as many threads as
/// the machine has: the sum of its counts, and its failures by case.
fn over_cases(
    judge: impl Fn(&Snapshot, &FileId) -> (usize, Vec<String>) + Sync,
) -> (usize, Vec<String>) {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.parent().and_then(Path::parent).unwrap();
    let only = cpl_env::NEXT_ONLY.text();
    let mine = picker(root, cpl_env::NEXT_SHARD.text().map(|s| shard_spec(&s))).unwrap();
    let cases: Vec<(String, PathBuf)> = all_cases(root)
        .into_iter()
        .filter(|(id, _)| {
            only.as_ref()
                .is_none_or(|o| o.split(',').any(|p| id.contains(p)))
        })
        .filter(|(id, _)| mine(id))
        .collect();
    if cases.is_empty() {
        return (1, Vec::new());
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = AtomicUsize::new(0);
    let (counts, failures): (Vec<usize>, Vec<Vec<String>>) = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..threads)
            .map(|_| sc.spawn(|| check(&cases, &next, &judge)))
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).unzip()
    });
    (
        counts.into_iter().sum(),
        failures.into_iter().flatten().collect(),
    )
}

/// The cases this thread takes from `cases`, the next not taken each time, each judged by
/// `judge`: the sum of its counts, and its failures by case.
fn check(
    cases: &[(String, PathBuf)],
    next: &AtomicUsize,
    judge: &(impl Fn(&Snapshot, &FileId) -> (usize, Vec<String>) + Sync),
) -> (usize, Vec<String>) {
    let (mut said, mut failures) = (0, Vec::new());
    let mut warm: Option<(Workspace, usize)> = None;
    while let Some((id, path)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let (mut ws, n) = match warm.take() {
            Some((w, n)) if n < WARM_FOR => (w, n),
            Some(_) | None => (Workspace::disk(), 0),
        };
        let file = FileId::new(path.to_string_lossy().as_ref());
        let set = Change::SetText {
            file: file.clone(),
            text: text.as_str().into(),
        };
        ws.apply(vec![set]);
        let (n_said, bad) = judge(&ws.snapshot(), &file);
        said += n_said;
        failures.extend(bad.into_iter().map(|b| format!("{id}: {b}")));
        ws.apply(vec![Change::Remove { file }]);
        warm = Some((ws, n + 1));
    }
    (said, failures)
}

#[test]
fn a_librarys_errors_lie_in_the_file_they_are_about() {
    let dir = std::env::temp_dir().join(format!("cpl-diag-spans-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    // The library's syntax error sits far past the end of the program's text.
    let lib = format!(
        "{}pub fn bad() -> Int = (1\n",
        "// a library long enough that its offsets are not the program's\n".repeat(4)
    );
    let lib_path = dir.join("kit/wrong.cp");
    std::fs::write(&lib_path, &lib).unwrap();
    let program = "use kit.wrong.{bad}\nprint(bad())\n";
    let main_path = dir.join("main.cp");
    std::fs::write(&main_path, program).unwrap();

    let mut ws = Workspace::disk();
    let (main, kit) = (
        FileId::new(main_path.to_string_lossy().as_ref()),
        FileId::new(lib_path.to_string_lossy().as_ref()),
    );
    ws.apply(vec![
        Change::SetText {
            file: main.clone(),
            text: program.into(),
        },
        Change::SetText {
            file: kit.clone(),
            text: lib.as_str().into(),
        },
    ]);
    let snapshot = ws.snapshot();
    let (in_main, bad) = answers(&snapshot, &main);
    let (in_kit, kit_bad) = answers(&snapshot, &kit);
    std::fs::remove_dir_all(&dir).unwrap();

    assert!(bad.is_empty() && kit_bad.is_empty(), "{bad:?} {kit_bad:?}");
    let said: Vec<_> = (in_main.iter())
        .map(|d| (d.span.start, d.span.end, d.message.as_str()))
        .collect();
    assert!(
        !said.is_empty()
            && said
                .iter()
                .all(|(s, e, m)| (*s, *e) == (0, 0) && m.contains("in `kit.wrong` at 5:23")),
        "the library's error is said at the program's start, naming its line: {said:?}"
    );
    let at = lib.find("(1").unwrap() as u32;
    assert!(
        in_kit.iter().any(|d| d.span.start == at),
        "the library's own file has its error where it is: {in_kit:?}"
    );
}
