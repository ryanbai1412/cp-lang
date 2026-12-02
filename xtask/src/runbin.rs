//! `cargo xtask run ARGS`: builds `cpl-next` from this checkout, then runs it on ARGS from the
//! caller's directory, so a manual run always has the current edits.
use std::path::Path;

/// `cpl-next`'s exit code, or 1 when it doesn't build.
pub fn main(root: &Path, args: &[String]) -> u8 {
    let build = ["build", "-q", "-p", "cpl-cases-bin", "--bin", "cpl-next"];
    if !crate::run(root, "cargo", &build) {
        eprintln!("run: build failed");
        return 1;
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), Into::into);
    let status = std::process::Command::new(Path::new(&target).join("debug/cpl-next"))
        .args(args)
        .status();
    let code = status.ok().and_then(|s| s.code());
    code.and_then(|c| u8::try_from(c).ok())
        .unwrap_or(crate::EXIT_INTERNAL)
}
