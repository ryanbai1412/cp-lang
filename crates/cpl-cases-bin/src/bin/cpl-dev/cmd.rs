//! `cpl-dev`'s commands, which `cpl-harness` answers alike: one compile, so the case runner
//! drives one binary and never two built apart.
use crate::cli::{self, code, file, has, judged, said, std_in_use};
use cpl_driver::facade::{Session, Snapshot, World};
use cpl_driver::IrStage;
use std::io::Write;

/// Runs `cpl-driver ARGS`; the caller puts it on the run's stack ([`cli::on_run_stack`]).
pub fn main(args: &[String]) {
    let args = args.to_vec();
    if let Some(f) = (args.iter()).find(|a| a.starts_with("--") && !FLAGS.contains(&a.as_str())) {
        eprintln!("cpl-dev: no flag `{f}`; usage: {USAGE}");
        crate::log::exit(2);
    }
    let has = |f: &str| has(&args, f);
    if args.first().is_some_and(|a| a == "dump") {
        return crate::dump::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "query") {
        return crate::query::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "code") {
        return crate::code::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "perf") {
        return crate::perf::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "dump-ir") {
        return dump_ir(&args[1..]);
    }
    if has("--dump-own") {
        return dump_own(&args);
    }
    if has("--std-hash") {
        return println!("{}", cpl_driver::facade::std_hash());
    }
    if has("--std-modules") {
        let std = judged(std_in_use(Snapshot::new(World::Closed), &args), &args);
        // `--std-modules std.x` shows the diagnostics of the modules it begins; alone, each
        // module's count.
        let at = args.iter().position(|a| a == "--std-modules");
        let only = at
            .and_then(|i| args.get(i + 1))
            .filter(|a| !a.starts_with("--"));
        for (m, ds) in Session::open(std).std_unchecked() {
            match only {
                None => println!("{m}\t{}", ds.len()),
                Some(o) if m.starts_with(o.as_str()) => {
                    ds.iter().for_each(|d| println!("{m}: {d}"))
                }
                Some(_) => {}
            }
        }
        return;
    }
    if let [_, extra, ..] = cli::positional(&args)[..] {
        eprintln!("cpl-dev: one FILE, but `{extra}` too; usage: {USAGE}");
        crate::log::exit(2);
    }
    let (c, judge) = cli::program_and_judge(&args, USAGE);
    if has("--check") {
        return;
    }
    if has("--cpp") {
        print!("{}", c.cpp());
        return;
    }
    // A file with an `@interactor` runs against it, stdin its hidden test (R06.4.3).
    if let Some(judge) = &judge {
        let mut hidden = Vec::new();
        let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut hidden);
        let run = |p: &cpl_driver::facade::Program, i| p.run_on(i);
        let echo = Box::new(std::io::stdout());
        let r = cpl_driver::interact::judged(&c, &judge.1, &hidden, echo, &run);
        let r = r.unwrap_or_else(|e| {
            eprintln!("cpl-dev: {e}");
            crate::log::exit(2);
        });
        let (said, failed) = cli::ruled(&c, judge, &r);
        eprint!("{said}");
        if let Some(code) = failed {
            crate::log::exit(code);
        }
        return;
    }
    // Output goes to stdout as the program flushes and reads, so an interactor sees each query.
    let mut input = c.streamed(Box::new(std::io::stdin()), Box::new(std::io::stdout()));
    input.log = crate::log::run_log(&args);
    let o = c.run_on(input);
    let c = &*c;
    eprint!("{}", said(c, &o));
    if o.trap.is_some() {
        crate::log::exit(cpl_ir::run::EXIT_TRAPPED);
    }
}

/// A session over FILE as it is on disk, with `--std` and `--judge` applied.
pub(crate) fn disk_session(args: &[String], path: &str) -> Session {
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        crate::log::exit(2);
    });
    let snapshot = std_in_use(Snapshot::new(World::Disk), args).with_file(path, &src);
    cli::open(judged(snapshot, args), args)
}

/// `--dump-own FILE`: each binding's frozen and lent places, from ownership's own walk.
fn dump_own(args: &[String]) {
    let Some(path) = file(args) else {
        eprintln!("usage: {USAGE}");
        crate::log::exit(2);
    };
    let session = disk_session(args, path);
    match session.ir(path, IrStage::Borrows) {
        Ok(text) => drop(std::io::stdout().write_all(text.as_bytes())),
        Err(ds) => {
            for d in ds.iter() {
                println!("{}", cli::shown(d, args));
            }
            crate::log::exit(code(session.verdict(path)));
        }
    }
}

/// `dump-ir --stage STAGE FILE`.
fn dump_ir(args: &[String]) {
    let at = args.iter().position(|a| a == "--stage");
    let stage = at
        .and_then(|i| args.get(i + 1))
        .and_then(|s| IrStage::named(s));
    let (Some(stage), Some(path)) = (stage, file(args)) else {
        eprintln!("usage: cpl-dev dump-ir --stage raw|owned|canonical|optimized FILE");
        crate::log::exit(2);
    };
    let session = disk_session(args, path);
    match session.ir(path, stage) {
        // A reader that stops early (`| head`) is not an error.
        Ok(text) => drop(std::io::stdout().write_all(text.as_bytes())),
        Err(ds) => {
            for d in ds.iter() {
                println!("{}", cli::shown(d, args));
            }
            crate::log::exit(code(session.verdict(path)));
        }
    }
}

const USAGE: &str = "cpl-dev FILE [--engine] [--cpp] [--check] [--work] [--json] [--trace] [--bodies] [--log TOPIC[=LEVEL][@ITEM],..] [--text] [--log-limit N] [--judge NAME=MB] [--std DIR] [--opt-limit N] | --std-modules [MODULE] | --dump-own FILE | --std-hash | dump-ir --stage STAGE FILE | dump FILE [--item GLOB] [--stage STAGE | --after-all] [--diff] [--limit N] [--text] | query FILE NAME[@GLOB] [--deps] [--limit N] [--text] | perf FILE [--by stage|query|key] [--run [--input F]] [--mem] [--limit N] [--text] | code FILE [--item GLOB] [--limit N] [--owned] [--text]";

/// The flags `cpl-dev` takes; any other is refused, never ignored.
const FLAGS: [&str; 27] = [
    "--log",
    "--log-limit",
    "--text",
    "--engine",
    "--cpp",
    "--check",
    "--work",
    "--json",
    "--trace",
    "--bodies",
    "--judge",
    "--std",
    "--std-modules",
    "--stage",
    "--dump-own",
    "--std-hash",
    "--item",
    "--diff",
    "--after-all",
    "--deps",
    "--by",
    "--limit",
    "--run",
    "--input",
    "--mem",
    "--owned",
    "--opt-limit",
];
