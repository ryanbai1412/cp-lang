//! `cargo xtask run ARGS`: builds `cpl-next` from this checkout, then runs it on ARGS from the
//! caller's directory, so a manual run always has the current edits.
use std::path::Path;

pub fn main(root: &Path, args: &[String]) -> bool {
    let build = ["build", "-q", "-p", "cpl-cases-bin", "--bin", "cpl-next"];
    if !crate::run(root, "cargo", &build) {
        eprintln!("run: build failed");
        return false;
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), Into::into);
    let status = std::process::Command::new(Path::new(&target).join("debug/cpl-next"))
        .args(args)
        .status();
    status.is_ok_and(|s| s.success())
}
