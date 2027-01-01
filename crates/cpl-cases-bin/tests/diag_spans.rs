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
//! On every case the compiler builds, a session ends as the one-shot run does (check
//! case.session-agree, `session/mod.rs`): checked here so each case is compiled once for both.
//!
//! The corpus is dealt to `PARTS` tests, each on every core, so none needs more than the
//! gate's 5 min. CI first deals the cases to the
//! conformance run's shards (`CPL_NEXT_SHARD`). Local runs can select substrings
//! (`CPL_NEXT_ONLY`) or exact case ids (`CPL_NEXT_CASES`).

use cpl_api::{Change, Depth, Diagnostic, FileId, Snapshot, Workspace};
use cpl_cases::run::all_cases;
use cpl_cases::shard::{hashed, picker, shard_spec};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

mod session;

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The tests the corpus is dealt to.
const PARTS: u64 = 4;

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

/// The properties every case holds in the editor, judged in one pass over the corpus: each
/// case is checked once for all of them, not once per property (a pass is about 6 min of
/// checking locally). A failure names its property. Each test judges one of `PARTS` parts.
#[test]
fn every_case_holds_in_the_editor_1() {
    holds_in_the_editor(1);
}

#[test]
fn every_case_holds_in_the_editor_2() {
    holds_in_the_editor(2);
}

#[test]
fn every_case_holds_in_the_editor_3() {
    holds_in_the_editor(3);
}

#[test]
fn every_case_holds_in_the_editor_4() {
    holds_in_the_editor(4);
}

fn holds_in_the_editor(part: u64) {
    let (counts, failures) = over_cases(part, |snapshot, file| {
        let f = snapshot.file(file).expect("the file is in the workspace");
        let mut failures = Vec::new();
        let (full, bad) = answers(snapshot, file);
        failures.extend(bad.into_iter().map(|b| format!("{SPANS}: {b}")));
        failures.extend(open_after_close(&full).map(|m| format!("{OPEN}: {m}")));
        let rejected = full.iter().any(|d| d.severity == cpl_api::Severity::Error);
        let reads = match rejected {
            true => {
                let differ = same_as_program(snapshot, file, &full);
                failures.extend(differ.map(|d| format!("{SAME}: {d}")));
                0
            }
            false => {
                let (reads, differ) = scope_reads(&f);
                failures.extend(differ.into_iter().map(|d| format!("{SCOPE}: {d}")));
                let line = |at: u32| f.text()[..at as usize].matches('\n').count() + 1;
                let disagree = f.resolve_disagrees().expect("not cancelled");
                failures.extend(
                    (disagree.iter()).map(|s| format!("{RESOLVE}: line {}", line(s.start))),
                );
                reads
            }
        };
        ([full.len(), usize::from(rejected), reads], failures)
    });
    // A focused selection can consist entirely of rejected programs.
    if let Some([said, rejected, reads, built]) = counts {
        assert!(built > 0, "no case builds");
        assert!(said > 0, "no case has a diagnostic");
        assert!(rejected > 0, "no case is rejected");
        assert!(reads > 0, "no case reads a name");
    }
    let (missed, rest): (Vec<&String>, Vec<&String>) = failures
        .iter()
        .partition(|f| f.contains(&format!(": {SCOPE}: ")));
    let (disagree, rest): (Vec<&String>, Vec<&String>) =
        (rest.into_iter()).partition(|f| f.contains(&format!(": {RESOLVE}: ")));
    let shown = |fs: &[&String]| fs.iter().map(|f| f.as_str()).collect::<Vec<_>>().join("\n");
    assert!(rest.is_empty(), "{}", shown(&rest));
    // Reads the editor misses, and reads `resolve(item)` and the body name differently: both
    // reached 0 (check.md 6.5, K7a) and stay there.
    assert!(
        missed.is_empty(),
        "{} missed:\n{}",
        missed.len(),
        shown(&missed)
    );
    let (n, all) = (disagree.len(), shown(&disagree));
    assert!(disagree.is_empty(), "{n} disagree:\n{all}");
}

/// check api.diag-spans-in-file.
const SPANS: &str = "outside its file";
/// check api.diag-same-as-program.
const SAME: &str = "editor and program differ";
/// check check.no-open-after-close.
const OPEN: &str = "open after close";
/// check.md 6.5, K7a.
const SCOPE: &str = "scope";
/// check.md 6.5, K7a: `resolve(item)` and the body.
const RESOLVE: &str = "resolve";

/// No case leaves a type variable open after its body's `close` (check
/// check.no-open-after-close, check.md 4.2): the checker says so as an internal error.
fn open_after_close(full: &[Diagnostic]) -> impl Iterator<Item = String> + '_ {
    (full.iter())
        .filter(|d| d.message.contains("open after its close"))
        .map(|d| d.message.clone())
}

/// The editor and `program` agree (check api.diag-same-as-program, features/diagnostics.md 1):
/// on a case the editor rejects, the `Full` diagnostics of its file are exactly those that
/// stop `program(file)`, in the same order.
fn same_as_program(snapshot: &Snapshot, file: &FileId, full: &[Diagnostic]) -> Option<String> {
    let stopped = match snapshot.program(file).expect("not cancelled") {
        Ok(_) => return Some("builds, though the editor reports an error".into()),
        Err(ds) => ds,
    };
    (stopped != full).then(|| {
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
        format!("editor: {}\n  program: {}", show(full), show(&stopped))
    })
}

/// On a case the editor accepts, each read scope alone decides names the binder it meets
/// (check.md 6.5, K7a): the facts `resolve(item)` takes over from `body`. The reads, and those
/// that name another or none.
fn scope_reads(f: &cpl_api::FileApi<'_>) -> (usize, Vec<String>) {
    let meets = cpl_syntax::scope::meets(&cpl_syntax::parse(f.text()).root);
    let line = |at: u32| f.text()[..at as usize].matches('\n').count() + 1;
    let differ = (meets.iter())
        .filter_map(|m| {
            let (read, binder) = (m.read.span(), m.binder.span());
            let named = f.name_at(read.start).expect("not cancelled");
            let got = (named.as_ref())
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
}

/// Judge each case in this part on as many threads as the machine has. Return
/// coverage counts for full runs and failures by case for every run. Without a
/// shard the parts are dealt by recorded cost; within one, by a hash of the case.
fn over_cases(
    part: u64,
    judge: impl Fn(&Snapshot, &FileId) -> ([usize; 3], Vec<String>) + Sync,
) -> (Option<[usize; 4]>, Vec<String>) {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.parent().and_then(Path::parent).unwrap();
    let only = cpl_env::NEXT_ONLY.text();
    let listed = cpl_cases::run::listed_cases();
    let shard = cpl_env::NEXT_SHARD.text().map(|s| shard_spec(&s));
    let mine = picker(root, shard.or(Some((part, PARTS)))).unwrap();
    let ours = |id: &str| shard.is_none() || hashed(id, PARTS) == part;
    let mut cases = all_cases(root);
    if let Some(ids) = &listed {
        cases.retain(|(id, _)| ids.contains(id));
        assert_eq!(
            cases.len(),
            ids.len(),
            "unknown editor case in CPL_NEXT_CASES"
        );
    }
    let cases: Vec<_> = cases
        .into_iter()
        .filter(|(id, _)| {
            only.as_ref()
                .is_none_or(|o| o.split(',').any(|p| id.contains(p)))
        })
        .filter(|(id, _)| mine(id) && ours(id))
        .collect();
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(cases.len());
    let next = AtomicUsize::new(0);
    let (counts, failures): (Vec<_>, Vec<_>) = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..threads)
            .map(|_| sc.spawn(|| check(&cases, &next, &judge)))
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).unzip()
    });
    let total = (only.is_none() && listed.is_none())
        .then(|| std::array::from_fn(|k| counts.iter().map(|c| c[k]).sum()));
    (total, failures.into_iter().flatten().collect())
}

/// The cases this thread takes from `cases`, the next not taken each time, each judged by
/// `judge`: the sum of its counts, and its failures by case.
fn check(
    cases: &[(String, PathBuf)],
    next: &AtomicUsize,
    judge: &(impl Fn(&Snapshot, &FileId) -> ([usize; 3], Vec<String>) + Sync),
) -> ([usize; 4], Vec<String>) {
    let (mut counts, mut failures) = ([0; 4], Vec::new());
    while let Some((id, path)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{id}: {e}"));
        // Each case forks the process's warm std, so no case pays to drop another's answers.
        let mut ws = Workspace::disk_warm();
        let file = FileId::new(path.to_string_lossy().as_ref());
        let set = Change::SetText {
            file: file.clone(),
            text: text.as_str().into(),
        };
        ws.apply(vec![set]);
        let snap = ws.snapshot();
        let (n_said, bad) = judge(&snap, &file);
        for (count, n) in counts.iter_mut().zip(n_said) {
            *count += n;
        }
        failures.extend(bad.into_iter().map(|b| format!("{id}: {b}")));
        if let Some(found) = session::agree(id, &text, &snap, &file) {
            counts[3] += 1;
            failures.extend(found);
        }
    }
    (counts, failures)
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
