//! `cargo xtask full`: the whole conformance suite in the background. It builds in the shared
//! target (so the cache is reused), copies the binaries it built to `target/full/<rev>/` and runs
//! those copies at the lowest priority, so later edits and rebuilds never swap a binary under a running suite.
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
            "cpl-next",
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
    let (Some(next), Some(oracle)) = (
        executable(&json, "cpl-next"),
        executable(&json, "cpl-next-oracle"),
    ) else {
        eprintln!("full: cargo named no `cpl-next`/`cpl-next-oracle` binary");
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
    for (from, to) in [
        (test.clone(), "programs"),
        (PathBuf::from(next), "cpl-next"),
        (PathBuf::from(oracle), "cpl-next-oracle"),
    ] {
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
    let pkg = root.join("crates/cpl-next");
    // Lowest priority: the suite only uses the cores the edit loop leaves idle.
    let child = Command::new("nice")
        .args(["-n", "19"])
        .arg(dest.join("programs"))
        .arg("every_case_has_its_recorded_status")
        .env("CPL_NEXT_BIN", dest.join("cpl-next"))
        .env("CPL_NEXT_ORACLE", dest.join("cpl-next-oracle"))
        .env("CARGO_MANIFEST_DIR", &pkg)
        .current_dir(&pkg)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn();
    match child {
        Ok(c) => {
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
fn executable(json: &str, name: &str) -> Option<String> {
    let line = (json.lines())
        .find(|l| l.contains(&format!("\"name\":\"{name}\"")) && l.contains("\"executable\":\""))?;
    let at = line.find("\"executable\":\"")? + "\"executable\":\"".len();
    let end = line[at..].find('"')?;
    Some(line[at..at + end].to_string())
}
