//! `cpl-dev dump FILE [--item GLOB] [--stage S | --after-all] [--diff] [--limit N] [--text]`:
//! each fn whose label matches GLOB, after each stage (or only S; with `--after-all` after each
//! optimizer pass, `opt.PASS`, in place of `optimized`), as `cpl-dump/1` JSON lines between a
//! `cpl-id/1` and a `cpl-end/1` record (signals.md 1a, 4.3). A fn's stages are adjacent, in
//! pipeline order. `--diff` gives each later stage only the lines it changed, and leaves out a
//! stage that changed nothing.
use crate::cli::{self, code, file};
use crate::log::{exit, glob, quote};
use crate::out::{limit, Out};
use cpl_api::dev::Dumped;
use cpl_driver::IrStage;

const STAGES: [(&str, IrStage); 4] = [
    ("raw", IrStage::Raw),
    ("owned", IrStage::Owned),
    ("canonical", IrStage::Canonical),
    ("optimized", IrStage::Optimized),
];
const LIMIT: usize = 200;

pub fn main(args: &[String]) {
    let value = |f: &str| (args.iter().position(|a| a == f)).map(|i| args.get(i + 1));
    let usage = || -> ! {
        eprintln!("usage: cpl-dev dump FILE [--item GLOB] [--stage raw|owned|canonical|optimized | --after-all] [--diff] [--limit N] [--text]");
        exit(2)
    };
    let after_all = args.iter().any(|a| a == "--after-all");
    let stages: Vec<_> = match value("--stage") {
        Some(_) if after_all => usage(),
        None if after_all => STAGES[..3].to_vec(),
        None => STAGES.to_vec(),
        Some(s) => match STAGES.iter().find(|(n, _)| Some(&n.to_string()) == s) {
            Some(st) => vec![*st],
            None => usage(),
        },
    };
    let item = match value("--item") {
        None => "*".to_string(),
        Some(Some(g)) => g.clone(),
        Some(None) => usage(),
    };
    let Some(limit) = limit(args, LIMIT) else {
        usage()
    };
    let (Some(path), 1) = (file(args), cli::positional(args).len()) else {
        usage()
    };
    let mut out = Out::new(args, limit);
    let (_, _, built) = crate::cmd::disk_build(args, path);
    // A program the front end rejects has no IR to show: its diagnostics, then where to look.
    let fail = |ds: std::sync::Arc<[cpl_driver::Diag]>| -> ! {
        for d in ds.iter() {
            match out.json {
                true => println!("{}", d.json()),
                false => println!("{}", cli::shown(d, args)),
            }
        }
        out.end(
            &[("diags", ds.len().to_string())],
            &rejected_next(path, &item),
        );
        exit(code(cpl_api::dev::Verdict::of(built.program())))
    };
    let mut by_stage: Vec<(String, Vec<Dumped>)> = Vec::new();
    for (name, stage) in &stages {
        match built.dump(*stage) {
            Ok(fs) => by_stage.push((name.to_string(), fs)),
            Err(ds) => fail(ds),
        }
    }
    if after_all {
        match built.dump_passes() {
            Ok(ps) => by_stage.extend(ps.into_iter().map(|(n, fs)| (format!("opt.{n}"), fs))),
            Err(ds) => fail(ds),
        }
    }
    let mut items: Vec<&str> = (by_stage.iter())
        .flat_map(|(_, fs)| fs.iter().map(|f| f.item.as_str()))
        .filter(|i| glob(&item, i))
        .collect();
    items.sort();
    items.dedup();
    let diff = args.iter().any(|a| a == "--diff");
    for it in &items {
        let mut before: Option<&str> = None;
        for (stage, fs) in &by_stage {
            let now = fs.iter().find(|f| f.item == *it).map(|f| f.text.as_str());
            match (diff, before, now) {
                (true, Some(b), Some(n)) if b == n => {}
                (true, Some(b), Some(n)) => record(&mut out, it, stage, "diff", &changed(b, n)),
                (_, _, Some(n)) => record(
                    &mut out,
                    it,
                    stage,
                    "ir",
                    &n.lines().map(String::from).collect::<Vec<_>>(),
                ),
                (_, Some(_), None) => record(&mut out, it, stage, "gone", &[]),
                (_, None, None) => {}
            }
            before = now.or(before);
        }
    }
    end(&out, items.len(), &item, &by_stage);
}

fn record(out: &mut Out, item: &str, stage: &str, what: &str, lines: &[String]) {
    if !out.room() {
        return;
    }
    if !out.json {
        println!("== {item} @ {stage} ({what})");
        return lines.iter().for_each(|l| println!("{l}"));
    }
    let body = match what {
        "gone" => "\"gone\":true".to_string(),
        _ => format!(
            "{}:[{}]",
            quote(what),
            lines.iter().map(|l| quote(l)).collect::<Vec<_>>().join(",")
        ),
    };
    println!(
        "{{\"schema\":\"cpl-dump/1\",\"item\":{},\"stage\":\"{stage}\",{body}}}",
        quote(item)
    );
}

/// The end record: on no match, the labels there are.
fn end(out: &Out, matched: usize, glob: &str, by_stage: &[(String, Vec<Dumped>)]) {
    let next = if matched == 0 {
        let mut all: Vec<&str> = (by_stage.iter())
            .flat_map(|(_, fs)| fs.iter().map(|f| f.item.as_str()))
            .collect();
        all.sort();
        all.dedup();
        let n = all.len();
        let some: Vec<&str> = all.into_iter().take(20).collect();
        format!(
            "no fn matches --item {glob}; {} of {n} that exist: {}",
            some.len(),
            some.join(", ")
        )
    } else if out.dropped() > 0 {
        "narrow with --item GLOB or --stage S, or raise --limit".to_string()
    } else {
        String::new()
    };
    out.end(&[("items", matched.to_string())], &next);
}

/// The lines `b` loses (`-N: text`, `N` its line in `b`) and `n` gains (`+N: text`), from their
/// longest common subsequence.
fn changed(b: &str, n: &str) -> Vec<String> {
    let (b, n): (Vec<&str>, Vec<&str>) = (b.lines().collect(), n.lines().collect());
    let mut lcs = vec![vec![0u32; n.len() + 1]; b.len() + 1];
    for i in (0..b.len()).rev() {
        for j in (0..n.len()).rev() {
            lcs[i][j] = if b[i] == n[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < b.len() || j < n.len() {
        if i < b.len() && j < n.len() && b[i] == n[j] {
            (i, j) = (i + 1, j + 1);
        } else if j < n.len() && (i == b.len() || lcs[i][j + 1] >= lcs[i + 1][j]) {
            out.push(format!("+{}: {}", j + 1, n[j]));
            j += 1;
        } else {
            out.push(format!("-{}: {}", i + 1, b[i]));
            i += 1;
        }
    }
    out
}

/// Where a dump of a rejected program sends you: the checker's decisions and its answers. A
/// query key names its item by path, so `main` is `program.main`.
fn rejected_next(path: &str, item: &str) -> String {
    format!(
        "rejected before IR; see what the checker decided: cargo xtask run {path} --check --log check=debug@{item}, or its answers: cargo xtask query {path} 'body@program.{item}'"
    )
}

#[cfg(test)]
mod tests {
    use super::{changed, rejected_next};

    #[test]
    fn a_rejected_dump_names_a_log_and_a_query_for_its_item() {
        let next = rejected_next("a.cp", "main");
        assert!(
            next.contains("cargo xtask run a.cp --check --log check=debug@main"),
            "{next}"
        );
        assert!(
            next.contains("cargo xtask query a.cp 'body@program.main'"),
            "{next}"
        );
    }

    #[test]
    fn a_diff_names_each_lost_and_gained_line() {
        assert_eq!(
            changed("a\nb\nc", "a\nx\nc\nd"),
            ["+2: x", "-2: b", "+4: d"]
        );
        assert!(changed("a\nb", "a\nb").is_empty());
    }
}
