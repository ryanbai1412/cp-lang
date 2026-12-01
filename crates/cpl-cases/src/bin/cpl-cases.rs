//! `cpl-cases`: the case runner from the command line, as `cargo xtask cases` calls it.
//!
//! cpl-cases --next BIN --oracle BIN [--cxx] [--bless] [--changed] [PART,...]
//! cpl-cases merge [--bless] FILE...
//!
//! Runs the cases whose ids contain a PART (every case without one), or with `--changed` the
//! case files changed since origin/main, and records their rows in `tests/status.tsv`.
//! `merge` records rows another run wrote instead, such as CI's shards' `status.tsv`
//! artifacts, which hold the C++ rows a local run never builds.

use cpl_cases::run;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("merge") {
        return merge(std::env::args().skip(2).collect());
    }
    let mut args = std::env::args().skip(1);
    let (mut next, mut oracle, mut parts) = (None, None, Vec::new());
    let (mut cxx, mut bless, mut changed) = (false, false, false);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--next" => next = args.next().map(PathBuf::from),
            "--oracle" => oracle = args.next().map(PathBuf::from),
            "--cxx" => cxx = true,
            "--bless" => bless = true,
            "--changed" => changed = true,
            _ if a.starts_with("--") => return usage(&format!("unknown flag {a}")),
            _ => parts.push(a),
        }
    }
    let (Some(next), Some(oracle)) = (next, oracle) else {
        return usage("--next and --oracle name the binaries under test");
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().expect("the checkout's root");
    let listed = changed.then(|| run::changed(&root));
    if listed.as_ref().is_some_and(|ids| ids.is_empty()) {
        println!("cpl-cases: no case file changed since origin/main");
        return ExitCode::SUCCESS;
    }
    run::init(run::Config {
        root,
        next,
        oracle,
        cxx,
        keep: false,
    });
    let only = (!parts.is_empty()).then(|| parts.join(","));
    let shard = None;
    match run::record(&run::Record {
        only,
        listed,
        shard,
        bless,
    }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Records the rows of each FILE in `tests/status.tsv`: better and new passing rows always,
/// worse ones with `--bless` or a `tests/debt.toml` row.
fn merge(args: Vec<String>) -> ExitCode {
    use cpl_cases::status;
    let bless = args.iter().any(|a| a == "--bless");
    let files: Vec<&String> = args.iter().filter(|a| *a != "--bless").collect();
    if files.is_empty() {
        return usage("merge needs the status files to merge");
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("tests/status.tsv");
    let mut got = status::Rows::new();
    for f in files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        match status::parse(&text) {
            Ok(rows) => got.extend(rows),
            Err(e) => return usage(&format!("{f}: {e}")),
        }
    }
    let listed = status::read(&path);
    let owed =
        status::owed(&std::fs::read_to_string(root.join("tests/debt.toml")).unwrap_or_default());
    let mut worse = 0;
    for (key, row) in &got {
        if status::compare(listed.get(key), row) == status::Change::Worse && !owed.contains(key) {
            let was = listed.get(key).map_or("no row", |r| r.verdict.as_str());
            println!("worse: {key}: {was} -> {}: {}", row.verdict, row.note);
            worse += 1;
        }
    }
    let merged = status::merge(&listed, &got, &[], bless, &owed);
    let changed = (merged.iter())
        .filter(|(k, r)| listed.get(*k) != Some(*r))
        .count();
    if let Err(e) = std::fs::write(&path, status::render(&merged)) {
        return usage(&format!("{}: {e}", path.display()));
    }
    println!(
        "cpl-cases: {} rows read, {changed} written, {worse} worse{}",
        got.len(),
        if bless {
            " (written: --bless)"
        } else {
            " (kept out; --bless records them)"
        }
    );
    ExitCode::SUCCESS
}

fn usage(why: &str) -> ExitCode {
    eprintln!("cpl-cases: {why}\nusage: cpl-cases --next BIN --oracle BIN [--cxx] [--bless] [--changed] [PART,...]\n       cpl-cases merge [--bless] FILE...");
    ExitCode::from(2)
}
