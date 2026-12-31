//! The front end on N threads is the front end on one (check case.parallel-agree): on every
//! case, a build's verdict, its diagnostics and the keys each query answered are the same when
//! `Db::each` runs keys side by side as when it runs them in order.

use cpl_api::dev::{Build, DbSetup};
use cpl_api::{Change, Config, FileId, Snapshot, StdSource, Workspace};
use cpl_base::tool::World;
use cpl_cases::run::all_cases;
use cpl_cases::shard::{picker, shard_spec};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The cases a pair of databases builds before both start afresh, as `diag_spans` warms.
const WARM_FOR: usize = 64;

/// What building `path` answered: built, or its diagnostics; then the keys each query answered
/// so far, which do not depend on thread order (`Db::keys`).
fn answer(s: &Snapshot, file: &FileId) -> String {
    let built = match s.build(file, &Build::default()).unwrap() {
        Ok(_) => "built".to_string(),
        Err(ds) => (ds.iter().map(|d| format!("{d:?}")))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    format!("{built}\n{:?}", s.keys().unwrap())
}

/// A disk workspace whose database runs `Db::each` on threads, or in key order without.
fn workspace(threads: bool) -> Workspace {
    let setup = DbSetup { threads, log: None };
    Workspace::with_db(Config::new(World::Disk), StdSource::Embedded, setup)
}

#[test]
fn every_build_on_n_threads_is_the_build_on_one() {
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
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let next = AtomicUsize::new(0);
    let (seen, failures): (Vec<usize>, Vec<Vec<String>>) = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..threads)
            .map(|_| sc.spawn(|| agree_on(&cases, &next)))
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).unzip()
    });
    let failures: Vec<String> = failures.into_iter().flatten().collect();
    assert!(seen.iter().sum::<usize>() > 0, "no case read");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The cases this thread takes from `cases`: how many it built both ways, and where the two
/// ways answered otherwise.
fn agree_on(cases: &[(String, PathBuf)], next: &AtomicUsize) -> (usize, Vec<String>) {
    let (mut seen, mut failures) = (0, Vec::new());
    let mut warm: Option<(Workspace, Workspace, usize)> = None;
    while let Some((id, file)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let file = FileId::new(&file.to_string_lossy());
        // Both databases see the same cases in the same order, so their keys stay comparable.
        let (mut side, mut alone, n) = match warm.take() {
            Some((p, s, n)) if n < WARM_FOR => (p, s, n),
            Some(_) | None => (workspace(true), workspace(false), 0),
        };
        for ws in [&mut side, &mut alone] {
            let text = text.as_str().into();
            ws.apply(vec![Change::SetText {
                file: file.clone(),
                text,
            }]);
        }
        let (a, b) = (
            answer(&side.snapshot(), &file),
            answer(&alone.snapshot(), &file),
        );
        seen += 1;
        if a != b {
            failures.push(format!("{id}: on N threads\n{a}\non one\n{b}"));
        }
        for ws in [&mut side, &mut alone] {
            let file = file.clone();
            ws.apply(vec![Change::Remove { file }]);
        }
        warm = Some((side, alone, n + 1));
    }
    (seen, failures)
}
