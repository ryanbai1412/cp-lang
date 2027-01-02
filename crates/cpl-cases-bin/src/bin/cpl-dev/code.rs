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
use cpl_base::log::{Event, Level, Log, Sink, Topic, Val};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const LIMIT: usize = 50;

#[derive(Default)]
struct Counts {
    total: i64,
    program: i64,
}

#[derive(Default)]
struct Rewrites(Mutex<BTreeMap<String, Counts>>);

impl Sink for Rewrites {
    fn on(&self, topic: Topic, level: Level, _: Option<&str>) -> bool {
        topic == Topic::Opt && level == Level::Debug
    }

    fn emit(&self, event: &Event<'_>) {
        if event.what != "rewrites" {
            return;
        }
        let [("pass", Val::Str(pass)), ("count", Val::Int(n)), ("program", Val::Bool(program))] =
            event.fields
        else {
            panic!("unexpected opt.rewrites fields: {:?}", event.fields);
        };
        let mut rows = self.0.lock().unwrap();
        let row = rows.entry((*pass).into()).or_default();
        row.total += n;
        if *program {
            row.program += n;
        }
    }
}

/// One row per program and recovery pass that ran, shared and submission.
/// `program` includes user functions, the top level and multitest entry.
/// The rest of `total` comes from std and compiler-generated functions.
pub fn rewrites(args: &[String]) {
    use cpl_api::dev::{Build, DbSetup};
    use cpl_api::{Change, Config, FileId, Workspace};
    use cpl_base::tool::World;
    use cpl_driver::host::CppStyle;

    let paths = cli::positional(args);
    if paths.is_empty() {
        eprintln!("usage: cpl-dev rewrites FILE... [--release]");
        exit(2);
    }
    let counts = Arc::new(Rewrites::default());
    let setup = DbSetup {
        threads: false,
        log: Some(counts.clone()),
    };
    let config = cli::judged(Config::new(World::Disk), args);
    let mut ws = Workspace::with_db(config, cli::std_in_use(args), setup);
    let mut failed = false;
    for path in paths {
        let file = FileId::new(path);
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("{path}: {e}");
            exit(2)
        });
        ws.apply(vec![Change::SetText {
            file: file.clone(),
            text: text.into(),
        }]);
        let result = cli::now(ws.snapshot().build(&file, &Build::default()))
            .and_then(|program| program.cpp_parts_logged(CppStyle::Compact, Log::to(&*counts)));
        let rows = std::mem::take(&mut *counts.0.lock().unwrap());
        ws.apply(vec![Change::Remove { file }]);
        if let Err(ds) = result {
            failed = true;
            for d in ds.iter() {
                eprintln!("{path}: {d}");
            }
            continue;
        }
        for (pass, row) in rows {
            println!(
                "{{\"schema\":\"cpl-rewrites/1\",\"file\":{},\"pass\":{},\"total\":{},\"program\":{}}}",
                quote(path), quote(&pass), row.total, row.program
            );
        }
    }
    if failed {
        exit(1);
    }
}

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
