//! `cpl-dev`'s commands, which `cpl-harness` answers alike: one compile, so the case runner
//! drives one binary and never two built apart.
use crate::cli::{self, code, file, has, said};
use cpl_api::dev::{Build, Built, Verdict};
use cpl_api::{FileId, Snapshot};
use cpl_base::log::Log;
use cpl_base::tool::World;
use cpl_driver::host::CppStyle;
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
    if args.first().is_some_and(|a| a == "check") {
        return crate::check::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "query") {
        return crate::query::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "emitted") {
        return crate::emitted::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "code") {
        return crate::code::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "rewrites") {
        return crate::code::rewrites(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "perf") {
        return crate::perf::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "dump-ir") {
        return dump_ir(&args[1..]);
    }
    if has("--std-hash") {
        return println!("{}", cpl_api::dev::std_hash());
    }
    if has("--std-modules") {
        let snapshot = cli::workspace(World::Closed, &args).snapshot();
        // `--std-modules std.x` shows the diagnostics of the modules it begins; alone, each
        // module's count.
        let at = args.iter().position(|a| a == "--std-modules");
        let only = at
            .and_then(|i| args.get(i + 1))
            .filter(|a| !a.starts_with("--"));
        for (m, ds) in cli::now(snapshot.std_unchecked()) {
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
    let compact = has("--cpp-compact");
    let readable = !compact && has("--cpp");
    if compact || readable || has("--cpp-sizes") {
        let sink = crate::log::sink(&args);
        let log = sink.as_deref().map_or(Log::OFF, |s| Log::to(s));
        let style = if readable {
            CppStyle::Readable
        } else {
            CppStyle::Compact
        };
        let parts = cli::printed(c.cpp_parts_logged(style, log));
        if compact || readable {
            for (_, text) in parts {
                print!("{text}");
            }
        } else {
            print!("{}", cpp_sizes(&parts));
        }
        return;
    }
    // A file with an `@interactor` runs against it, stdin its hidden test (R06.4.3).
    if let Some(judge) = &judge {
        let mut hidden = Vec::new();
        let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut hidden);
        let run = |p: &cpl_api::dev::Program, i| p.run_on(i);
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
    let seen = cli::Seen::default();
    let stdin = seen.tee(std::io::stdin());
    let mut input = c.streamed(stdin, Box::new(std::io::stdout()));
    input.log = crate::log::run_log(&args);
    let o = c.run_on(input);
    let c = &*c;
    eprint!("{}", said(c, &o));
    if o.trap.is_some() {
        let note = match has("--trace") {
            true => cpl_driver::trace::locals_note(&o.events).unwrap_or_default(),
            false => cli::noted(&args, &seen.taken()),
        };
        eprint!("{note}");
    }
    if o.trap.is_some() {
        crate::log::exit(cpl_ir::run::EXIT_TRAPPED);
    }
}

/// A snapshot holding FILE as it is on disk, with `--std`, `--judge` and `--log` applied, and
/// FILE's top level built as the dev answers read it.
pub(crate) fn disk_build(args: &[String], path: &str) -> (Snapshot, FileId, Built) {
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        crate::log::exit(2);
    });
    let (snapshot, file) = cli::one_file(cli::workspace(World::Disk, args), path, &src);
    let built = cli::now(snapshot.built(&file, &Build::default()));
    (snapshot, file, built)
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
    let (_, _, built) = disk_build(args, path);
    let text =
        (built.dump(stage)).map(|fs| fs.into_iter().map(|d| d.text + "\n").collect::<String>());
    match text {
        // A reader that stops early (`| head`) is not an error.
        Ok(text) => drop(std::io::stdout().write_all(text.as_bytes())),
        Err(ds) => {
            for d in ds.iter() {
                println!("{}", cli::shown(d, args));
            }
            crate::log::exit(code(Verdict::of(built.program())));
        }
    }
}

const USAGE: &str = "cpl-dev FILE [--engine] [--cpp | --cpp-compact] [--cpp-sizes] [--release] [--check] [--work] [--json] [--trace] [--bodies] [--log TOPIC[=LEVEL][@ITEM],..] [--text] [--log-limit N] [--judge NAME=MB] [--std DIR] [--opt-limit N] | --std-modules [MODULE] | --std-hash | dump-ir --stage STAGE FILE | dump FILE [--item GLOB] [--stage STAGE | --after-all] [--diff] [--limit N] [--text] | check FILE | query FILE NAME[@GLOB] [--deps] [--limit N] [--text] | perf FILE [--by stage|query|key] [--run [--input F]] [--edit F] [--mem] [--limit N] [--text] | rewrites FILE... [--release] | code FILE [--item GLOB] [--limit N] [--owned] [--text] | emitted FILE [--events | --lowered | --coherence] | emitted --batch LIST [--events | --lowered | --coherence] [--time] [--digest] | emitted --std-bodies [--coherence]";

/// The flags `cpl-dev` takes; any other is refused, never ignored.
const FLAGS: [&str; 38] = [
    "--batch",
    "--time",
    "--digest",
    "--events",
    "--lowered",
    "--coherence",
    "--std-bodies",
    "--log",
    "--log-limit",
    "--text",
    "--engine",
    "--cpp",
    "--cpp-compact",
    "--cpp-sizes",
    "--release",
    "--check",
    "--work",
    "--json",
    "--trace",
    "--bodies",
    "--judge",
    "--std",
    "--std-modules",
    "--stage",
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
    "--edit",
    "--owned",
    "--made",
    "--opt-limit",
];

/// The C++'s bytes by part (cpp-size.md S0): the total, each part with the fns summed, then
/// the ten largest fns.
fn cpp_sizes(parts: &[(String, String)]) -> String {
    let total: usize = parts.iter().map(|(_, t)| t.len()).sum();
    let mut fns: Vec<(usize, &str)> = (parts.iter())
        .filter_map(|(n, t)| Some((t.len(), n.strip_prefix("fn ")?)))
        .collect();
    let mut out = format!("C++ by part: {total} bytes\n");
    for (n, t) in parts.iter().filter(|(n, _)| !n.starts_with("fn ")) {
        if n == "main" {
            let bytes: usize = fns.iter().map(|(b, _)| b).sum();
            out += &format!("  {:<12}{bytes:>8}  ({} fns)\n", "fns", fns.len());
        }
        out += &format!("  {n:<12}{:>8}\n", t.len());
    }
    fns.sort_by(|a, b| b.cmp(a));
    out += "largest fns:\n";
    for (bytes, name) in fns.iter().take(10) {
        out += &format!("  {bytes:>8}  {name}\n");
    }
    out
}
