//! `cpl-dev emitted FILE [--events | --lowered | --coherence] | --batch LIST [..] [--time] [--digest] |
//! --std-bodies [--coherence]`:
//! everything a build of FILE decides, as text, for `cargo xtask same-ir` to compare across
//! revisions: the program's code and tables (`Program::emitted`) and what link reached, in the
//! declarations' order; or, for a program that does not build, its diagnostics. The compiler
//! line each message records is masked everywhere: it moves with code (`Msg::origin`). `--lowered` gives every lowering answer the build
//! computed instead, `{:#?}` by query and key, whether or not it builds; `--std-bodies [--coherence]` every
//! std fn's body lowered over std alone. `--coherence` gives ranked and
//! replaced impls and front-end diagnostics, including overload failures.
//!
//! `--batch LIST` does the same for each file LIST names, one per line, in one process that
//! loads std once: a `cpl-batch/1 PATH` line, then the file's text, in LIST's order. A file
//! that panics the compiler gives `panicked` and the files after it a fresh workspace. With
//! `--time` the line also gives link's own time building the file, `link_us=N`; with `--digest`
//! it ends `digest=HEX`, the text's FNV-1a, and the text is left out, so a run over thousands of
//! files writes kilobytes.
use crate::cli::{self, file, judged, std_in_use};
use crate::log::exit;
use crate::out::fnv;
use crate::perf::Timed;
use cpl_api::dev::{Build, DbSetup};
use cpl_api::{Change, Config, FileId, Snapshot, Workspace};
use cpl_base::log::Topic;
use cpl_base::tool::World;
use std::io::Write;
use std::sync::Arc;

pub fn main(args: &[String]) {
    if cli::has(args, "--std-bodies") {
        let snapshot = cli::workspace(World::Disk, args).snapshot();
        if cli::has(args, "--coherence") {
            return print!("{}", masked(&coherence(&snapshot, None)));
        }
        return print!("{}", masked(&cli::now(snapshot.lowered_std())));
    }
    let list = (args.iter().position(|a| a == "--batch")).and_then(|i| args.get(i + 1));
    if let Some(list) = list {
        return batch(args, list);
    }
    let one = cli::positional(args).len() == 1;
    let (Some(path), true) = (file(args), one) else {
        eprintln!("usage: cpl-dev emitted FILE [--events | --lowered | --coherence] | --batch LIST [--events | --lowered | --coherence] [--time] [--digest] | --std-bodies [--coherence]");
        exit(2)
    };
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        exit(2)
    });
    let (snapshot, file) = cli::one_file(cli::workspace(World::Disk, args), path, &src);
    print!("{}", masked(&decided(&snapshot, &file, args)));
}

/// What `file`'s build in `snapshot` decides, as `main` prints it.
fn decided(snapshot: &Snapshot, file: &FileId, args: &[String]) -> String {
    let build = Build {
        events: cli::has(args, "--events"),
        ..Build::default()
    };
    if cli::has(args, "--coherence") {
        return coherence(snapshot, Some(file));
    }
    if cli::has(args, "--lowered") {
        return cli::now(snapshot.lowered(file, &build));
    }
    let emitted = cli::now(snapshot.build(file, &build))
        .and_then(|p| Ok(format!("{}reached\n{}", p.emitted()?, p.reached())));
    match emitted {
        Ok(text) => text,
        Err(ds) => (ds.iter())
            .map(|d| {
                let mut d = d.clone();
                d.origin = None;
                format!("{d:#?}\n")
            })
            .collect(),
    }
}

/// Compare the entire front-end diagnostic list so a changed code,
/// wording or location cannot make a failure fall out of the comparison.
fn coherence(snapshot: &Snapshot, file: Option<&FileId>) -> String {
    let mut out = match cli::now(snapshot.coherence(file)) {
        Ok(text) => text,
        Err(d) => return format!("{d:#?}\n"),
    };
    if let Some(file) = file {
        for d in cli::now(snapshot.check_only(file)).diagnostics {
            out.push_str(&format!("{d:#?}\n"));
        }
    } else {
        for (module, ds) in cli::now(snapshot.std_unchecked()) {
            for mut d in ds {
                d.origin = None;
                out.push_str(&format!("{module} {d:#?}\n"));
            }
        }
    }
    out
}

/// `decided` for each file `list` names, in one workspace (see the module doc).
fn batch(args: &[String], list: &str) {
    let text = std::fs::read_to_string(list).unwrap_or_else(|e| {
        eprintln!("{list}: {e}");
        exit(2)
    });
    let (time, digest) = (cli::has(args, "--time"), cli::has(args, "--digest"));
    let open = || {
        let timed = time.then(|| Arc::new(Timed::new(Topic::Query, false)));
        let setup = match &timed {
            Some(t) => DbSetup {
                threads: false,
                log: Some(t.clone()),
            },
            None => DbSetup::default(),
        };
        let config = judged(Config::new(World::Disk), args);
        (Workspace::with_db(config, std_in_use(args), setup), timed)
    };
    let (mut ws, mut timed) = open();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for path in text.lines().filter(|l| !l.is_empty()) {
        let file = FileId::new(path);
        let said = match std::fs::read_to_string(path) {
            Ok(src) => {
                let (at, text) = (file.clone(), src.into());
                ws.apply(vec![Change::SetText { file: at, text }]);
                let snapshot = ws.snapshot();
                if let Some(t) = &timed {
                    t.forget();
                }
                let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    masked(&decided(&snapshot, &file, args))
                }));
                got.ok()
            }
            Err(e) => Some(format!("unreadable: {e}\n")),
        };
        let link = (timed.as_ref()).map_or(String::new(), |t| {
            format!(" link_us={}", t.stage_us("link"))
        });
        let text = said.clone().unwrap_or_else(|| "panicked\n".into());
        let _ = match digest {
            true => writeln!(out, "cpl-batch/1 {path}{link} digest={:016x}", fnv(&text)),
            false => write!(out, "cpl-batch/1 {path}{link}\n{text}"),
        };
        match said {
            Some(_) => {
                ws.apply(vec![Change::Remove { file }]);
            }
            None => (ws, timed) = open(),
        }
    }
    let _ = out.flush();
}

/// `text` with each `Location { .. }` a message's origin prints emptied.
fn masked(text: &str) -> String {
    const AT: &str = "Location {";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(AT) {
        let Some(end) = rest[i..].find('}') else {
            break;
        };
        out.push_str(&rest[..i]);
        out.push_str("Location { .. }");
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    out
}
