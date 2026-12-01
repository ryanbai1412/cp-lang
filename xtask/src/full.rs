//! `cargo xtask full`: the whole conformance suite's front end and engines in the background (the
//! C++ builds are CI's: they are most of a run's time). It builds in the shared target (so the
//! cache is reused), copies the test it built to `target/full/<rev>/` and freezes `cpl-harness` as `xtask cases` does, and runs those copies at
//! the lowest priority, so later edits and rebuilds never swap a binary under a running suite.
//! The suite runs in a process group of its own, named in `target/full/pgid`: a new run stops the
//! last one's whole group first, so no suite outlives the next (old runs left oracles running
//! for an hour).
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn main(root: &Path, _args: &[String]) -> bool {
    let Some(json) = crate::output(
        root,
        "cargo",
        &[
            "test",
            "-q",
            "-p",
            "cpl-cases-bin",
            "--test",
            "programs",
            "--no-run",
            "--message-format=json",
        ],
    ) else {
        eprintln!("full: build failed");
        return false;
    };
    let Some(test) = executable(&json, "programs") else {
        eprintln!("full: cargo named no `programs` test binary");
        return false;
    };
    let test = PathBuf::from(test);
    let Some(harness) = crate::cases::freeze(root, &json) else {
        return false;
    };
    let rev = crate::output(root, "git", &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let dirty = crate::output(root, "git", &["status", "--porcelain", "-uno"])
        .is_some_and(|s| !s.trim().is_empty());
    let name = format!("{}{}", rev.trim(), if dirty { "-dirty" } else { "" });
    let dest = root.join("target/full").join(&name);
    if let Err(e) = std::fs::create_dir_all(&dest) {
        eprintln!("full: {}: {e}", dest.display());
        return false;
    }
    for (from, to) in [(test.clone(), "programs")] {
        if let Err(e) = std::fs::copy(&from, dest.join(to)) {
            eprintln!("full: copy {}: {e}", from.display());
            return false;
        }
    }
    let log = dest.join("log");
    let Ok((out, err)) = std::fs::File::create(&log).and_then(|f| Ok((f.try_clone()?, f))) else {
        eprintln!("full: cannot write {}", log.display());
        return false;
    };
    let pgid = root.join("target/full/pgid");
    if let Ok(last) = std::fs::read_to_string(&pgid) {
        let _ = Command::new("kill")
            .arg("--")
            .arg(format!("-{}", last.trim()))
            .status();
    }
    let pkg = root.join("crates/cpl-cases-bin");
    // Lowest priority: the suite only uses the cores the edit loop leaves idle.
    let child = Command::new("nice")
        .args(["-n", "19"])
        .arg(dest.join("programs"))
        .arg("every_case_has_its_recorded_status")
        .env("CPL_HARNESS", &harness)
        .env("CARGO_MANIFEST_DIR", &pkg)
        .current_dir(&pkg)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .process_group(0)
        .spawn();
    match child {
        Ok(c) => {
            let _ = std::fs::write(&pgid, c.id().to_string());
            eprintln!(
                "full: running {name} as pid {}; log {}",
                c.id(),
                log.display()
            );
            true
        }
        Err(e) => {
            eprintln!("full: spawn: {e}");
            false
        }
    }
}

/// The `executable` of the compiler-artifact message for test target `name`.
pub fn executable(json: &str, name: &str) -> Option<String> {
    let line = (json.lines())
        .find(|l| l.contains(&format!("\"name\":\"{name}\"")) && l.contains("\"executable\":\""))?;
    let at = line.find("\"executable\":\"")? + "\"executable\":\"".len();
    let end = line[at..].find('"')?;
    Some(line[at..at + end].to_string())
}
