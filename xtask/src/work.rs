//! `cargo xtask work [--fix] [--time]`: the reference files' deterministic work (check
//! counter.check-work): each one's query keys and emitted C++ bytes, from `cpl-dev FILE
//! --work`, as `work.REF.keys` and `work.REF.cpp-bytes` rows of `tests/metrics.toml`, which
//! may only fall, with its instance counts (counter.instances) as `work.REF.insts`, `.widest`
//! and `.fns`, and the deep copies ownership made where the source wrote none as
//! `work.REF.made-copies` (decision 767 allows none). Keys, not query runs: how many rounds a cycle takes to settle varies with
//! thread order. `--time` is check bench.check-cold: each reference's cold `--check` wall
//! time on a release build, median of five, against 150 ms (nightly; Markdown on stdout); one
//! over fails unless tests/debt.toml owes it (`bench: check-cold.REF under N ms`).
use crate::metrics::{self, Dir, Metrics, METRICS};
use std::path::Path;
use std::time::Instant;

/// The reference files: a 200-line std-heavy model and a contest port.
pub const REFERENCES: [(&str, &str); 2] = [
    ("bag", "spec/conformance/std-models/bag.cp"),
    ("noip02p4", "corpus/problems/noip02p4/port.cp"),
];
const COLD_MS: f64 = 150.0;
const RUNS: usize = 5;

pub fn main(root: &Path, args: &[String]) -> bool {
    let has = |f: &str| args.iter().any(|a| a == f);
    let release = has("--time");
    let mut build = vec!["build", "-q", "-p", "cpl-cases-bin", "--bin", "cpl-dev"];
    if release {
        build.push("--release");
    }
    if !crate::run(root, "cargo", &build) {
        eprintln!("work: cpl-driver did not build");
        return false;
    }
    let bin = root.join(if release {
        "target/release/cpl-dev"
    } else {
        "target/debug/cpl-dev"
    });
    let bin = bin.to_string_lossy().into_owned();
    let out = match release {
        true => time(root, &bin, has("--record")),
        false => count(root, &bin, has("--fix")),
    };
    for line in &out {
        eprintln!("work: {line}");
    }
    out.is_empty()
}

/// `work.REF.NAME` for each reference's ratcheted counts.
fn measure(root: &Path, bin: &str) -> Result<Metrics, String> {
    let mut m = Metrics::new();
    for (name, file) in REFERENCES {
        let text = crate::output(root, bin, &[file, "--work"])
            .ok_or_else(|| format!("{file}: `cpl-driver --work` failed"))?;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('\t') else {
                continue;
            };
            if [
                "queries",
                "cpp-bytes",
                "insts",
                "widest",
                "fns",
                "made-copies",
            ]
            .contains(&k)
            {
                let v = v
                    .parse()
                    .map_err(|_| format!("{file}: bad count `{line}`"))?;
                let k = if k == "queries" { "keys" } else { k };
                m.insert(format!("work.{name}.{k}"), (v, Dir::Down));
            }
        }
    }
    Ok(m)
}

fn count(root: &Path, bin: &str, fix: bool) -> Vec<String> {
    let path = root.join(METRICS);
    let recorded = match metrics::parse(&std::fs::read_to_string(&path).unwrap_or_default()) {
        Ok(m) => m,
        Err(e) => return vec![e],
    };
    let measured = match measure(root, bin) {
        Ok(m) => m,
        Err(e) => return vec![e],
    };
    let mut out: Vec<String> = (metrics::worsened(&recorded, &measured, &metrics::owed(root)))
        .into_iter()
        .map(|w| format!("{METRICS}: {w}; fix it, or add a debt row `metric: NAME`"))
        .collect();
    let mut next = metrics::advanced(&recorded, &measured);
    next.retain(|k, _| !k.starts_with("work.") || measured.contains_key(k));
    if next != recorded && out.is_empty() {
        match fix {
            true => {
                let _ = crate::artifact::write(&path, metrics::render(&next));
                eprintln!("work: wrote {METRICS}");
            }
            false => out.push(format!(
                "{METRICS} is stale; `cargo xtask work --fix` records it"
            )),
        }
    }
    out
}

/// A Markdown table of each reference's median cold `--check`, and each one over budget that
/// tests/debt.toml doesn't owe ([`crate::bench::judge`]).
fn time(root: &Path, bin: &str, record: bool) -> Vec<String> {
    let at = crate::front::checkout(root);
    let (mut medians, mut measures) = (Vec::new(), Vec::new());
    println!("| reference | lines | cold check, median of {RUNS} (ms) | budget (ms) |\n|---|---|---|---|");
    for (name, file) in REFERENCES {
        let mut ms: Vec<f64> = (0..RUNS)
            .map(|_| {
                let start = Instant::now();
                let _ = crate::output(root, bin, &[file, "--check"]);
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        let lines = std::fs::read_to_string(root.join(file)).map_or(0, |t| t.lines().count());
        println!("| {name} | {lines} | {:.0} | {COLD_MS:.0} |", ms[RUNS / 2]);
        medians.push(format!("{name} {:.0} ms", ms[RUNS / 2]));
        measures.push(crate::bench::Measure {
            name: format!("check-cold.{name}"),
            ms: ms[RUNS / 2].round() as u64,
            budget: COLD_MS as u64,
        });
    }
    if record {
        let result = format!(
            "cold check, median of {RUNS}: {} (budget {COLD_MS:.0} ms)",
            medians.join(", ")
        );
        crate::front::record(root, "bench.check-cold", &at, &result);
    }
    let (fail, note) = crate::bench::judge(&measures, &crate::bench::owed(root));
    note.iter().for_each(|n| println!("- {n}"));
    fail
}
