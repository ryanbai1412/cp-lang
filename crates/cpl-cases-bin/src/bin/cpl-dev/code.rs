//! `cpl-dev code FILE [--item GLOB] [--limit N] [--owned] [--made] [--text]`: what each fn of FILE's
//! optimized program (`--owned`: ownership's output, before `opt`) does that costs at run time
//! (signals.md 7a, "Generated code"), one `cpl-code/1` record per fn whose label matches GLOB: heap copies
//! (and how many of them are `.clone()` calls), moves, drops, bounds and other checks,
//! allocations and calls left in. The most copies first, then allocations, then calls.
//! `--made` lists instead the copies the compiler made where the source wrote none, as
//! `COUNT USE ROOT whole|part TEMP ITEM` lines: what takes each copy, what it copies and the role
//! of the compiler temporary it fills or reads (`-` when the program names both ends).
use crate::cli::{self, code, file};
use crate::log::{exit, glob, quote};
use crate::out::{limit, Out};

const LIMIT: usize = 50;

pub fn main(args: &[String]) {
    let usage = || -> ! {
        eprintln!("usage: cpl-dev code FILE [--item GLOB] [--limit N] [--owned] [--made] [--text]");
        exit(2)
    };
    let item = match (args.iter().position(|a| a == "--item")).map(|i| args.get(i + 1)) {
        None => "*".to_string(),
        Some(Some(g)) => g.clone(),
        Some(None) => usage(),
    };
    let one = crate::cli::positional(args).len() == 1;
    let (Some(limit), Some(path), true) = (limit(args, LIMIT), file(args), one) else {
        usage()
    };
    let (_, _, built) = crate::cmd::disk_build(args, path);
    if args.iter().any(|a| a == "--made") {
        return made(&built, args, &item);
    }
    let mut rows = match built.census(args.iter().any(|a| a == "--owned")) {
        Ok(rows) => rows,
        Err(ds) => {
            ds.iter().for_each(|d| println!("{}", cli::shown(d, args)));
            exit(code(cpl_api::dev::Verdict::of(built.program())))
        }
    };
    rows.retain(|(l, _)| glob(&item, l));
    rows.sort_by_key(|(l, c)| (std::cmp::Reverse((c.copies, c.allocs, c.calls)), l.clone()));
    let mut out = Out::new(args, limit);
    for (label, c) in &rows {
        if !out.room() {
            continue;
        }
        let counts = [
            ("copies", c.copies),
            ("clones", c.clones),
            ("moves", c.moves),
            ("drops", c.drops),
            ("bounds", c.bounds),
            ("checks", c.checks),
            ("allocs", c.allocs),
            ("calls", c.calls),
        ];
        match out.json {
            true => {
                let fields: String = counts
                    .iter()
                    .map(|(k, n)| format!(",\"{k}\":{n}"))
                    .collect();
                println!(
                    "{{\"schema\":\"cpl-code/1\",\"item\":{}{fields}}}",
                    quote(label)
                );
            }
            false => {
                let fields: Vec<String> = counts.iter().map(|(k, n)| format!("{n} {k}")).collect();
                println!("{label}: {}", fields.join(", "));
            }
        }
    }
    let next = match out.dropped() {
        0 => format!("cpl-dev dump {path} --item ITEM --stage optimized: one fn's code"),
        _ => "narrow with --item GLOB or raise --limit".to_string(),
    };
    out.end(&[("fns", rows.len().to_string())], &next);
}

/// `--made`: each fn's compiler-made copies, counted by what takes the copy, what it copies and
/// the compiler temporary involved (`-` for none).
fn made(built: &cpl_api::dev::Built, args: &[String], item: &str) {
    let owned = args.iter().any(|a| a == "--owned");
    let mut counts = std::collections::BTreeMap::new();
    for (label, m) in built.made(owned).unwrap_or_default() {
        if glob(item, &label) {
            *counts.entry((label, m)).or_insert(0u32) += 1;
        }
    }
    for ((label, m), n) in counts {
        let part = if m.whole { "whole" } else { "part" };
        let temp = if m.temp.is_empty() { "-" } else { &m.temp };
        println!("{n} {:?} {:?} {part} {temp} {label}", m.by, m.root);
    }
}
