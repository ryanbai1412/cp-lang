//! `cargo xtask why CASE`: builds `cpl-next` from this checkout, then shows one case with
//! `cpl-cases why` (`cpl_cases::why`): its rows, their causes and a rerun alone.
use std::path::Path;

/// `cpl-cases why`'s exit code, or 1 when `cpl-next` doesn't build.
pub fn main(root: &Path, args: &[String]) -> u8 {
    let build = ["build", "-q", "-p", "cpl-cases-bin", "--bin", "cpl-next"];
    if !crate::run(root, "cargo", &build) {
        eprintln!("why: build failed");
        return 1;
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), Into::into);
    let bin = Path::new(&target).join("debug/cpl-next");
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
