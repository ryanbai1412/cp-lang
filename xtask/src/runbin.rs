//! `cargo xtask run ARGS`: builds `cpl-dev` from this checkout, then runs it on ARGS from the
//! caller's directory, so a manual run always has the current edits.
use std::path::Path;

/// `cpl-dev`'s exit code, or 1 when it doesn't build.
pub fn main(root: &Path, args: &[String]) -> u8 {
    main_in(root, args, None)
}

/// [`main`] on a build in cargo profile `profile` (`dev` when `None`).
pub fn main_in(root: &Path, args: &[String], profile: Option<&str>) -> u8 {
    let mut build = vec!["build", "-q", "-p", "cpl-cases-bin", "--bin", "cpl-driver"];
    build.extend(profile.map(|p| ["--profile", p]).into_iter().flatten());
    if !crate::run(root, "cargo", &build) {
        eprintln!("run: build failed");
        return 1;
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), Into::into);
    let dir = profile.unwrap_or("debug");
    let status = std::process::Command::new(Path::new(&target).join(dir).join("cpl-driver"))
        .args(args)
        .status();
    let code = status.ok().and_then(|s| s.code());
    code.and_then(|c| u8::try_from(c).ok())
        .unwrap_or(crate::EXIT_INTERNAL)
}
