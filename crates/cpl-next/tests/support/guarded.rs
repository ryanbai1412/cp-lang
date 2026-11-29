//! The commit tier's guard on the rejections a checker change most often loses, run by
//! `programs.rs` beside the full run it stands in for.

use super::*;

/// The suites whose rejections the commit tier guards: their borrow, escape and sequence
/// errors are the ones a checker change most often stops reporting (12be3511f took
/// next_wrong_accepts from 20 to 62 with no commit-tier test failing).
const GUARDED_SUITES: [&str; 3] = ["core-05/", "core-06/", "std-seq/"];

/// The ids of `tests/old-parser-accepts.txt`: ruled forms (decision 13) the old parser still
/// accepts on main, so cpl-next on main accepts them too until slice 2 parses with its own.
fn old_parser_accepts(here: &Path) -> std::collections::BTreeSet<String> {
    let root = here.parent().and_then(Path::parent).unwrap();
    let text =
        std::fs::read_to_string(root.join("tests/old-parser-accepts.txt")).unwrap_or_default();
    (text.lines())
        .filter_map(|l| l.split('#').next().map(str::trim))
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

/// The commit tier's wrong-accept guard: every `// expect: E…` case of [`GUARDED_SUITES`] that
/// passing.txt lists, bar the old parser's ruled accepts, is checked by cpl-next's checker alone,
/// nothing run, and none may be accepted. A wrong error is the full run's to judge, as is a case
/// the lists already hold as wrong.
#[test]
fn guarded_rejections_stay_rejected() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let passing = list(&here.join("tests/passing.txt"));
    let accepted = old_parser_accepts(here);
    let cases: Vec<(String, PathBuf)> = all_cases()
        .into_iter()
        .filter(|(id, _)| GUARDED_SUITES.iter().any(|s| id.starts_with(s)))
        .filter(|(id, _)| passing.contains_key(id) && !accepted.contains(id))
        .filter(|(_, path)| {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            matches!(parse_header(&text), Ok(Expect::Diag { code, .. }) if !code.starts_with('L'))
                && header_values(&text, "tool:").is_empty()
        })
        .collect();
    assert!(!cases.is_empty(), "no guarded rejection was found");
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let snapshot = (cases.iter()).fold(Snapshot::new(World::Disk), |s, (_, path)| {
        let text = std::fs::read_to_string(path).expect("the case is read");
        s.with_file(path.to_string_lossy(), text)
    });
    let next = std::sync::atomic::AtomicUsize::new(0);
    let accepted = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (cases, snapshot, next, accepted) = (&cases, &snapshot, &next, &accepted);
            // A session per thread over every case: std is checked once a thread, and a case's
            // verdict reads only its own file and std.
            let ours = move || {
                let session = Session::open(snapshot.clone());
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((id, path)) = cases.get(i) else {
                        break;
                    };
                    if session.verdict(&path.to_string_lossy()) == Verdict::Accepted {
                        accepted.lock().unwrap().push(id.clone());
                    }
                }
            };
            std::thread::Builder::new()
                .stack_size(1 << 30)
                .spawn_scoped(scope, ours)
                .expect("a checker thread starts");
        }
    });
    let mut accepted = accepted.into_inner().unwrap();
    accepted.sort();
    assert!(
        accepted.is_empty(),
        "cpl-next now accepts {} case(s) that expect an error, of {} guarded: {}",
        accepted.len(),
        cases.len(),
        accepted.join(", ")
    );
}
