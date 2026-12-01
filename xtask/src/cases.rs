//! `cargo xtask cases [--changed] [--cxx] [--bless] [PART..]`: the hot loop's conformance run.
//! It builds cpl-cases-bin's binaries and runs the cases through `cpl-cases`, front end and engines
//! only unless `--cxx` (the C++ corpus is CI's: its g++ builds are most of a run's time).
use std::path::Path;

pub fn main(root: &Path, args: &[String]) -> bool {
    let Some(json) = crate::output(
        root,
        "cargo",
        &[
            "build",
            "-q",
            "-p",
            "cpl-cases-bin",
            "--bins",
            "--message-format=json",
        ],
    ) else {
        eprintln!("cases: build failed");
        return false;
    };
    let (Some(next), Some(oracle)) = (
        crate::full::executable(&json, "cpl-next"),
        crate::full::executable(&json, "cpl-next-oracle"),
    ) else {
        eprintln!("cases: cargo named no `cpl-next`/`cpl-next-oracle` binary");
        return false;
    };
    let mut cmd = vec![
        "run",
        "-q",
        "-p",
        "cpl-cases",
        "--bin",
        "cpl-cases",
        "--",
        "--next",
        &next,
        "--oracle",
        &oracle,
    ];
    cmd.extend(args.iter().map(String::as_str));
    crate::run(root, "cargo", &cmd)
}
