//! `cargo xtask why CASE|FILE`: builds `cpl-harness` from this checkout and freezes it the way
//! `xtask cases` does, then shows one case, or any `.cp` file, with `cpl-cases why`
//! (`cpl_cases::why`): its rows, their causes and a rerun alone on the frozen build, whose
//! identity the rerun's `cpl-id/1` record names.
use std::path::Path;

/// `cpl-cases why`'s exit code, or 1 when `cpl-harness` doesn't build.
pub fn main(root: &Path, args: &[String]) -> u8 {
    let build = [
        "build",
        "-q",
        "-p",
        "cpl-cases-bin",
        "--bin",
        "cpl-harness",
        "--message-format=json",
    ];
    let Some(json) = crate::output(root, "cargo", &build) else {
        eprintln!("why: build failed");
        return 1;
    };
    let Some(bin) = crate::cases::freeze(root, &json) else {
        return 1;
    };
    let bin = bin.to_string_lossy();
    let mut cmd = vec![
        "run",
        "-q",
        "-p",
        "cpl-cases",
        "--bin",
        "cpl-cases",
        "--",
        "why",
    ];
    cmd.extend(args.iter().map(String::as_str));
    cmd.extend(["--bin", &bin]);
    crate::status(root, "cargo", &cmd)
}
