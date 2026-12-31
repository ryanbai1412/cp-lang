//! `cargo xtask warm-check [CPL]`: the warm `cpl check` of `print(1)` (check perf.warm-check),
//! std's answers loaded from the cache the first run wrote, median of several runs against a
//! budget. A slower allocator or a cache that stops loading shows here first: losing mimalloc
//! went unnoticed until this check. CPL defaults to `target/release/cpl`.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const BUDGET_MS: f64 = 150.0;
const RUNS: usize = 9;

/// Milliseconds one `cpl check FILE` took with `cache` as its cache home, or `None` on failure.
fn timed(cpl: &Path, file: &Path, cache: &Path) -> Option<f64> {
    let start = Instant::now();
    let out = Command::new(cpl)
        .arg("check")
        .arg(file)
        .env("XDG_CACHE_HOME", cache)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| start.elapsed().as_secs_f64() * 1000.0)
}

pub fn main(root: &Path, args: &[String]) -> bool {
    let cpl = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/release/cpl"));
    let dir = root.join("target/warm-check");
    let _ = std::fs::remove_dir_all(&dir);
    let (file, cache) = (dir.join("print.cp"), dir.join("cache"));
    if std::fs::create_dir_all(&cache).is_err()
        || crate::artifact::write(&file, "print(1)\n").is_err()
    {
        eprintln!("warm-check: cannot write {}", dir.display());
        return false;
    }
    let Some(cold) = timed(&cpl, &file, &cache) else {
        eprintln!("warm-check: `{} check` failed", cpl.display());
        return false;
    };
    let stored = !crate::ws::listed(&cache.join("cpl")).is_empty();
    if !stored {
        eprintln!(
            "warm-check: the first run wrote no std cache under {}",
            cache.display()
        );
        return false;
    }
    let mut warm = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let Some(ms) = timed(&cpl, &file, &cache) else {
            eprintln!("warm-check: a warm `cpl check` failed");
            return false;
        };
        warm.push(ms);
    }
    warm.sort_by(f64::total_cmp);
    let median = warm[RUNS / 2];
    let ok = median <= BUDGET_MS;
    println!(
        "budget perf.warm-check: median {median:.0} ms of {RUNS} warm runs (budget {BUDGET_MS:.0}), \
         min {:.0}, max {:.0}, cold {cold:.0}: {}",
        warm[0],
        warm[RUNS - 1],
        if ok { "ok" } else { "over" }
    );
    ok
}
