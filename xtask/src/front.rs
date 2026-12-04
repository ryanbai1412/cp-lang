//! `cargo xtask front [--record]`: check bench.corpus-front. Builds the release `cpl-harness`,
//! copies it to `target/frozen-release/`, runs every case's front end through the copy with no
//! kept verdict (`cpl-cases --fresh`, which records better rows in tests/status.tsv like any
//! `cargo xtask cases` run), then `cpl-cases front` over the run's `front.tsv`, which fails when
//! the p95 or max is over its budget or a case has no time. `--record` appends the result to
//! [`BENCH`], where p1.3b's exit looks for it.
use std::path::Path;
use std::process::Command;

/// Recorded bench results, one row each (`cargo xtask front --record`, `work --time --record`).
pub const BENCH: &str = "plan/next/bench.tsv";
const HEADER: &str = "check\tcommit\tthreads\tresult";

pub fn main(root: &Path, args: &[String]) -> bool {
    let at = checkout(root);
    let build = [
        "build",
        "-q",
        "--release",
        "-p",
        "cpl-cases-bin",
        "--bin",
        "cpl-harness",
    ];
    if !crate::run(root, "cargo", &build) {
        eprintln!("front: the release cpl-harness did not build");
        return false;
    }
    let dir = root.join("target/frozen-release");
    let bin = dir.join("cpl-harness");
    let copied = std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::copy(root.join("target/release/cpl-harness"), &bin));
    if let Err(e) = copied {
        eprintln!("front: copy the harness to {}: {e}", bin.display());
        return false;
    }
    let bin = bin.to_string_lossy().into_owned();
    let cases = [
        "run",
        "-q",
        "-p",
        "cpl-cases",
        "--bin",
        "cpl-cases",
        "--",
        "--bin",
        &bin,
    ];
    if !crate::run(root, "cargo", &[&cases[..], &["--fresh"]].concat()) {
        eprintln!("front: rows moved from tests/status.tsv (ci.yml judges them); timing the run");
    }
    let front = [
        "run",
        "-q",
        "-p",
        "cpl-cases",
        "--bin",
        "cpl-cases",
        "--",
        "front",
        "--measures",
    ];
    let out = Command::new("cargo")
        .args([&front[..], &["target/cpl-driver/front.tsv"]].concat())
        .current_dir(root)
        .output();
    let Ok(out) = out else {
        eprintln!("front: cpl-cases front did not start");
        return false;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let (rows, shown): (Vec<&str>, Vec<&str>) =
        text.lines().partition(|l| l.starts_with("measure\t"));
    shown.iter().for_each(|l| println!("{l}"));
    eprint!("{}", String::from_utf8_lossy(&out.stderr));
    let line = shown.first().copied().unwrap_or_default();
    if args.iter().any(|a| a == "--record") && line.starts_with("front end:") {
        record(root, "bench.corpus-front", &at, line);
    }
    let Some(measures) = measures(&rows) else {
        eprintln!("front: cpl-cases front printed no measures");
        return false;
    };
    let (fail, note) = crate::bench::judge(&measures, &crate::bench::owed(root));
    note.iter().for_each(|n| println!("- {n}"));
    fail.iter().for_each(|f| eprintln!("front: {f}"));
    out.status.success() && fail.is_empty()
}

/// The `measure<TAB>NAME<TAB>MS<TAB>BUDGET` rows of `cpl-cases front --measures`.
fn measures(rows: &[&str]) -> Option<Vec<crate::bench::Measure>> {
    let read = |l: &str| match l.split('\t').collect::<Vec<_>>()[..] {
        ["measure", name, ms, budget] => Some(crate::bench::Measure {
            name: name.to_string(),
            ms: ms.parse().ok()?,
            budget: budget.parse().ok()?,
        }),
        _ => None,
    };
    let all: Option<Vec<_>> = rows.iter().map(|l| read(l)).collect();
    all.filter(|m| !m.is_empty())
}

/// The commit a bench measures, `+edits` when tracked files differ from it. Taken before the
/// run, whose rows may move tests/status.tsv.
pub fn checkout(root: &Path) -> String {
    let git = |args: &[&str]| crate::output(root, "git", args).unwrap_or_default();
    let mut commit = git(&["rev-parse", "--short=9", "HEAD"]).trim().to_string();
    // A bench recorded just before is no edit to what this one measures.
    let skip = format!(":(exclude){BENCH}");
    if !git(&[
        "status",
        "--porcelain",
        "--untracked-files=no",
        "--",
        ".",
        &skip,
    ])
    .trim()
    .is_empty()
    {
        commit += "+edits";
    }
    commit
}

/// Appends `check`'s `result`, measured at `commit` ([`checkout`]), to [`BENCH`].
pub fn record(root: &Path, check: &str, commit: &str, result: &str) {
    let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
    let path = root.join(BENCH);
    let mut text = std::fs::read_to_string(&path).unwrap_or_else(|_| format!("{HEADER}\n"));
    text += &format!("{}\n", row(check, commit, threads, result));
    match crate::artifact::write(&path, &text) {
        Ok(()) => eprintln!("front: recorded {check} in {BENCH}"),
        Err(e) => eprintln!("front: write {BENCH}: {e}"),
    }
}

fn row(check: &str, commit: &str, threads: usize, result: &str) -> String {
    format!(
        "{check}\t{commit}\t{threads}\t{}",
        result.replace('\t', " ")
    )
}

/// Whether [`BENCH`]'s `text` holds a result of `check`.
pub fn recorded(text: &str, check: &str) -> bool {
    (text.lines().skip(1)).any(|l| l.split('\t').next() == Some(check))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_row_is_found_by_its_check() {
        let text = format!("{HEADER}\n{}\n", row("bench.a", "abc", 8, "x\ty"));
        assert!(text.ends_with("bench.a\tabc\t8\tx y\n"));
        assert!(recorded(&text, "bench.a"));
        assert!(!recorded(&text, "bench.b"));
        assert!(!recorded(HEADER, "check"));
    }
}
