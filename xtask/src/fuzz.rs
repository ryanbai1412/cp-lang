//! `cargo xtask fuzz [--seed S] [--count N] [--cxx] [--limit N]` and `cargo xtask reduce FILE
//! (--has TEXT | --origin AT | --differ BACKEND) [--exit N] [--on BACKEND]`: build and freeze `cpl-harness`,
//! then run `cpl-cases fuzz`
//! (`cpl_cases::fuzz`: generated programs on every backend) or `cpl-cases reduce`
//! (`cpl_cases::reduce`) on the frozen copy.
use std::path::Path;

/// `cpl-cases SUB ARGS --bin HARNESS` on a frozen `cpl-harness`, for `fuzz` and `reduce`: its exit
/// code, or 1 when the harness doesn't build.
pub fn main(root: &Path, sub: &str, args: &[String]) -> u8 {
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
        eprintln!("fuzz: build failed");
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
        sub,
    ];
    cmd.extend(args.iter().map(String::as_str));
    cmd.extend(["--bin", &bin]);
    crate::status(root, "cargo", &cmd)
}
