//! `cpl-cases`: the case runner from the command line, as `cargo xtask cases` calls it.
//!
//! cpl-cases --next BIN --oracle BIN [--cxx] [--bless] [--changed] [PART,...]
//!
//! Runs the cases whose ids contain a PART (every case without one), or with `--changed` the
//! case files changed since origin/main, and records their rows in `tests/status.tsv`.

use cpl_cases::run;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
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

fn usage(why: &str) -> ExitCode {
    eprintln!("cpl-cases: {why}\nusage: cpl-cases --next BIN --oracle BIN [--cxx] [--bless] [--changed] [PART,...]");
    ExitCode::from(2)
}
