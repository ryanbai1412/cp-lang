//! `cargo xtask prof -p PKG FILTER`: the tests nextest's `FILTER` picks in `PKG`, built in the
//! `profiling` profile (release speed, line tables) with frame pointers and run under
//! `perf record -g`; prints the hottest functions. Its own target dir keeps the dev build warm.
use std::path::Path;

const OUT: &str = "target/prof";

pub fn main(root: &Path, args: &[String]) -> bool {
    let Some((pkg, filter)) = parse(args) else {
        eprintln!(
            "usage: cargo xtask prof -p PKG FILTER (a nextest filterset, e.g. 'test(std_clean)')"
        );
        return false;
    };
    let target = root.join(OUT);
    let nextest = |extra: &[&str]| {
        let mut cmd = std::process::Command::new("cargo");
        cmd.args([
            "nextest",
            "run",
            "--cargo-profile",
            "profiling",
            "-p",
            &pkg,
            "-E",
            &filter,
        ])
        .args(extra)
        .env("CARGO_TARGET_DIR", &target)
        .env("RUSTFLAGS", "-C force-frame-pointers=yes")
        .current_dir(root);
        cmd
    };
    if !nextest(&["--no-run"]).status().is_ok_and(|s| s.success()) {
        return false;
    }
    let data = target.join("perf.data");
    let run = nextest(&["--no-capture"]);
    let recorded = std::process::Command::new("perf")
        .args(["record", "-g", "-o"])
        .arg(&data)
        .arg("--")
        .arg(run.get_program())
        .args(run.get_args())
        .envs(run.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .current_dir(root)
        .status();
    if !recorded.is_ok_and(|s| s.success()) {
        eprintln!("prof: perf record failed (is perf installed and perf_event_paranoid <= 2?)");
        return false;
    }
    let data = data.display().to_string();
    let report = [
        "report",
        "--stdio",
        "--no-children",
        "--percent-limit",
        "1",
        "-i",
        &data,
    ];
    let ok = crate::run(root, "perf", &report);
    eprintln!("prof: perf report -i {data} for the rest");
    ok
}

/// `-p PKG FILTER`: the package and the filterset.
fn parse(args: &[String]) -> Option<(String, String)> {
    match args {
        [p, pkg, filter] if p == "-p" => Some((pkg.clone(), filter.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prof_takes_a_package_and_a_filter() {
        let a = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            super::parse(&a(&["-p", "cpl-cases-bin", "test(std_clean)"])),
            Some(("cpl-cases-bin".into(), "test(std_clean)".into()))
        );
        assert_eq!(super::parse(&a(&["test(std_clean)"])), None);
    }
}
