//! `cargo xtask full`: the whole conformance suite's front end and engines in the background (the
//! C++ builds are CI's: they are most of a run's time). It builds in the shared target (so the
//! cache is reused), copies the test to `target/full/<rev>/`, freezes its own `cpl-harness` and runs those copies at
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
    let Some(harness) = freeze(root, &json) else {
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
    if let Err(e) = std::fs::copy(&test, dest.join("programs")) {
        eprintln!("full: copy {}: {e}", test.display());
        return false;
    }
    let log = dest.join("log");
    let Ok((out, err)) = crate::artifact::open(&log).and_then(|f| Ok((f.try_clone()?, f))) else {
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
            let _ = crate::artifact::write(&pgid, c.id().to_string());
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

// A full run starts workers throughout its lifetime. Focused builds can
// rotate through the entire cases cache before the last worker starts.
fn freeze(root: &Path, json: &str) -> Option<PathBuf> {
    crate::cases::freeze_in(root, json, &root.join("target/frozen-full"))
}

/// The `executable` of the compiler-artifact message for test target `name`.
pub fn executable(json: &str, name: &str) -> Option<String> {
    let line = (json.lines())
        .find(|l| l.contains(&format!("\"name\":\"{name}\"")) && l.contains("\"executable\":\""))?;
    let at = line.find("\"executable\":\"")? + "\"executable\":\"".len();
    let end = line[at..].find('"')?;
    Some(line[at..at + end].to_string())
}

#[test]
fn focused_builds_cannot_evict_a_running_suites_harness() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let root = std::env::temp_dir().join(format!("full-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let built = root.join("harness");
    let json = format!(
        r#"{{"name":"cpl-harness","executable":"{}"}}"#,
        built.display()
    );
    let build = |id: &str| {
        crate::artifact::write(&built, format!("#!/bin/sh\necho {id}\n")).unwrap();
        fs::set_permissions(&built, fs::Permissions::from_mode(0o755)).unwrap();
    };
    build("full");
    let full = freeze(&root, &json).unwrap();
    for id in 0..5 {
        build(&id.to_string());
        crate::cases::freeze(&root, &json).unwrap();
    }
    let answer = crate::output(&root, full.to_str().unwrap(), &["--build-id"]);
    fs::remove_dir_all(root).unwrap();
    assert_eq!(answer.as_deref(), Some("full\n"));
}
