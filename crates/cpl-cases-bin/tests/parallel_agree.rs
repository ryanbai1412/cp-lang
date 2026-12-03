//! The front end on N threads is the front end on one (check case.parallel-agree): on every
//! case, a build's verdict, its diagnostics and the keys each query answered are the same when
//! `Db::each` runs keys side by side as when it runs them in order.

use cpl_cases::run::all_cases;
use cpl_cases::shard::{in_shard, shard_spec};
use cpl_driver::facade::{Entry, Session, Snapshot, World};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The cases a pair of databases builds before both start afresh, as `session_agree` warms.
const WARM_FOR: usize = 64;

/// What building `path` answered: built, or its diagnostics; then the keys each query answered
/// so far, which do not depend on thread order (`Db::keys`).
fn answer(s: &Session, path: &str) -> String {
    let built = match s.program(path, &Entry::Program) {
        Ok(_) => "built".to_string(),
        Err(ds) => (ds.iter().map(|d| format!("{d:?}")))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    format!("{built}\n{:?}", s.keys())
}

#[test]
fn every_build_on_n_threads_is_the_build_on_one() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.parent().and_then(Path::parent).unwrap();
    let only = cpl_env::NEXT_ONLY.text();
    let shard = cpl_env::NEXT_SHARD.text().map(|s| shard_spec(&s));
    let cases: Vec<(String, PathBuf)> = all_cases(root)
        .into_iter()
        .filter(|(id, _)| {
            only.as_ref()
                .is_none_or(|o| o.split(',').any(|p| id.contains(p)))
        })
        .filter(|(id, _)| shard.is_none_or(|(i, n)| in_shard(id, i, n)))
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
    let mut warm: Option<(Session, Session, usize)> = None;
    while let Some((id, file)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let path = file.to_string_lossy().into_owned();
        let snapshot = || Snapshot::new(World::Disk).with_file(&path, &text);
        // Both databases see the same cases in the same order, so their keys stay comparable.
        let (side, alone) = match &warm {
            Some((p, s, n)) if *n < WARM_FOR => (p.at(snapshot()), s.at(snapshot())),
            Some(_) | None => (Session::open(snapshot()), Session::serial(snapshot())),
        };
        let (a, b) = (answer(&side, &path), answer(&alone, &path));
        seen += 1;
        if a != b {
            failures.push(format!("{id}: on N threads\n{a}\non one\n{b}"));
        }
        warm = match warm {
            Some((p, s, n)) if n < WARM_FOR => Some((p, s, n + 1)),
            Some(_) | None => Some((side, alone, 1)),
        };
    }
    (seen, failures)
}
