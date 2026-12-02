//! `cargo xtask bench-loop`: the warm agent loop's three timings (check bench.loop), appended to
//! `plan/next/loop.tsv`: a one-line edit to a compiler stage then a `cpl-next` rebuild (< 20 s),
//! the same edit then that crate's tests (< 60 s), and the commit hook (< 10 s). Run it warm,
//! after one build; it restores the edited file whatever happens. The edit adds a public
//! item, so every crate downstream of the stage rebuilds, as after a real change.
use std::path::Path;
use std::time::Instant;

pub const TREND: &str = "plan/next/loop.tsv";
const HEADER: &str = "commit\trebuild_s\tcrate_loop_s\thook_s";
const EDITED: &str = "crates/cpl-next-check/src/lib.rs";
const BUDGETS: [(&str, f64); 3] = [("rebuild", 20.0), ("crate loop", 60.0), ("hook", 10.0)];

/// Seconds `cmd args` took, or `None` when it failed.
fn timed(root: &Path, cmd: &str, args: &[&str]) -> Option<f64> {
    let start = Instant::now();
    crate::run(root, cmd, args).then(|| start.elapsed().as_secs_f64())
}

fn measure(root: &Path, original: &str) -> Option<[f64; 3]> {
    let path = root.join(EDITED);
    let edit = |n: u32| {
        crate::artifact::write(
            &path,
            format!("{original}#[doc(hidden)]\npub const LOOP_BENCH: u32 = {n};\n"),
        )
        .ok()
    };
    edit(1)?;
    let rebuild = timed(
        root,
        "cargo",
        &["build", "-q", "-p", "cpl-cases-bin", "--bin", "cpl-next"],
    )?;
    edit(2)?;
    let crate_loop = timed(
        root,
        "cargo",
        &["nextest", "run", "--cargo-quiet", "-p", "cpl-next-check"],
    )?;
    crate::artifact::write(&path, original).ok()?;
    let hook = timed(root, ".githooks/pre-commit", &[])?;
    Some([rebuild, crate_loop, hook])
}

pub fn main(root: &Path, _args: &[String]) -> bool {
    let path = root.join(EDITED);
    let Ok(original) = std::fs::read_to_string(&path) else {
        eprintln!("bench-loop: can't read {EDITED}");
        return false;
    };
    if !crate::run(
        root,
        "cargo",
        &["build", "-q", "-p", "cpl-cases-bin", "--bin", "cpl-next"],
    ) {
        return false;
    }
    let got = measure(root, &original);
    let restored = crate::artifact::write(&path, &original).is_ok();
    let Some(times) = got else {
        eprintln!("bench-loop: a step failed");
        return false;
    };
    let commit =
        crate::output(root, "git", &["rev-parse", "--short=9", "HEAD"]).unwrap_or_default();
    let trend = root.join(TREND);
    let mut text = std::fs::read_to_string(&trend).unwrap_or_else(|_| format!("{HEADER}\n"));
    text += &format!(
        "{}\t{:.1}\t{:.1}\t{:.1}\n",
        commit.trim(),
        times[0],
        times[1],
        times[2]
    );
    let mut ok = restored && crate::artifact::write(&trend, text).is_ok();
    for ((name, budget), t) in BUDGETS.iter().zip(times) {
        let over = t >= *budget;
        ok &= !over;
        println!(
            "bench-loop: {name} {t:.1}s (budget {budget}s){}",
            if over { "  OVER" } else { "" }
        );
    }
    ok
}
