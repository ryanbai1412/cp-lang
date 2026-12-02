//! `cargo xtask coverage [--crate C] [--limit N] [CASE ARGS..]`: compiler code no case reaches
//! (signals.md 7b). Builds `cpl-harness` with `-C instrument-coverage` into `target/cov`, its
//! own target folder so the edit loop's build stays warm, runs the cases through it
//! (`--focused` unless CASE ARGS or `--all` are given; always `--fresh`, since a kept verdict runs no
//! code) and has `cpl-cases coverage` read `cargo llvm-cov report --json`. Needs
//! cargo-llvm-cov and the llvm-tools-preview component.
use std::path::Path;
use std::process::Command;

pub fn main(root: &Path, args: &[String]) -> u8 {
    let dir = root.join("target/cov");
    let (report, mut cases) = split(args);
    let all = cases.iter().any(|a| a == "--all");
    cases.retain(|a| a != "--all");
    let Some(env) = cov_env(root, &dir) else {
        eprintln!("coverage: `cargo llvm-cov show-env` failed; install cargo-llvm-cov and run `rustup component add llvm-tools-preview`");
        return crate::EXIT_INTERNAL;
    };
    if let Ok(entries) = std::fs::read_dir(&dir) {
        (entries.flatten())
            .filter(|e| e.path().extension().is_some_and(|x| x == "profraw"))
            .for_each(|e| drop(std::fs::remove_file(e.path())));
    }
    let build = ["build", "-q", "-p", "cpl-cases-bin", "--bin", "cpl-harness"];
    if !ok(
        Command::new("cargo").args(build).envs(env.iter().cloned()),
        root,
    ) {
        eprintln!("coverage: the instrumented cpl-harness build failed");
        return crate::EXIT_INTERNAL;
    }
    let bin = dir.join("debug/cpl-harness").to_string_lossy().into_owned();
    let mut run = vec!["-n", "19", "cargo", "run", "-q", "-p", "cpl-cases"];
    run.extend(["--bin", "cpl-cases", "--", "--bin", &bin, "--fresh"]);
    if cases.is_empty() && !all {
        run.push("--focused");
    }
    run.extend(cases.iter().map(String::as_str));
    let profile = env.iter().filter(|(k, _)| k == "LLVM_PROFILE_FILE");
    if !ok(Command::new("nice").args(&run).envs(profile.cloned()), root) {
        eprintln!("coverage: the case run reported findings; its coverage is still counted");
    }
    let json = dir.join("cov.json").to_string_lossy().into_owned();
    let export = ["llvm-cov", "report", "--json", "--output-path", &json];
    if !ok(
        Command::new("cargo").args(export).envs(env.iter().cloned()),
        root,
    ) {
        eprintln!("coverage: `cargo llvm-cov report` failed");
        return crate::EXIT_INTERNAL;
    }
    crate::cases_bin(root, "coverage", &[&[json], report.as_slice()].concat())
}

/// `args` split into the report's flags (`--crate C`, `--limit N`) and the case run's.
fn split(args: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut report, mut cases) = (Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if matches!(a.as_str(), "--crate" | "--limit") {
            report.push(a.clone());
            report.extend(it.next().cloned());
        } else {
            cases.push(a.clone());
        }
    }
    (report, cases)
}

/// The variables that make cargo build instrumented into `dir` and report from it.
fn cov_env(root: &Path, dir: &Path) -> Option<Vec<(String, String)>> {
    let out = Command::new("cargo")
        .args(["llvm-cov", "show-env", "--sh"])
        .env("CARGO_TARGET_DIR", dir)
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let mut env = exports(&String::from_utf8_lossy(&out.stdout));
    env.push((
        "CARGO_TARGET_DIR".into(),
        dir.to_string_lossy().into_owned(),
    ));
    Some(env)
}

/// The `export K='V'` lines of a shell script.
fn exports(sh: &str) -> Vec<(String, String)> {
    (sh.lines())
        .filter_map(|l| l.strip_prefix("export ")?.split_once('='))
        .map(|(k, v)| (k.to_string(), v.trim_matches('\'').to_string()))
        .collect()
}

fn ok(cmd: &mut Command, root: &Path) -> bool {
    cmd.current_dir(root).status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    #[test]
    fn report_flags_go_to_the_report_and_the_rest_to_the_cases() {
        let args = ["--crate", "cpl-next-own", "core-05", "--limit", "5"].map(String::from);
        let (report, cases) = super::split(&args);
        assert_eq!(report, ["--crate", "cpl-next-own", "--limit", "5"]);
        assert_eq!(cases, ["core-05"]);
    }

    #[test]
    fn show_env_exports_are_read_unquoted() {
        let sh = "export A='x y'\nexport B=1\n# c";
        let want = [("A", "x y"), ("B", "1")].map(|(k, v)| (k.to_string(), v.to_string()));
        assert_eq!(super::exports(sh), want);
    }
}
