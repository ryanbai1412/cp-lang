//! Argv to [`Args`] (spec/tools/cli.md Rcli.1): one place that knows each command's options.
use std::fmt;

/// A command that answers with a [`crate::Report`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Check,
    Lint,
    Fix,
    Migrate,
    Run,
    Judge,
    Stress,
    Build,
    Fmt,
    Doc,
    Help,
    Version,
}

/// What argv asks for: a report, or the language server on stdio.
#[derive(Debug)]
pub enum Invocation {
    Report(Box<Args>),
    Lsp,
}

/// A usage error, about one command or about `cpl` as a whole.
#[derive(Debug, PartialEq, Eq)]
pub struct Usage {
    pub message: String,
    pub command: Option<&'static str>,
}

impl fmt::Display for Usage {
    /// Rcli.1: the message, then the command's usage or where the commands are listed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "cpl: {}", self.message)?;
        match self.command.and_then(crate::help::info) {
            Some(info) => writeln!(f, "usage: {}", info.usage),
            None => writeln!(f, "run `cpl --help` for the commands"),
        }
    }
}

/// A command's arguments, and the inputs [`crate::read`] took for it.
#[derive(Debug)]
pub struct Args {
    pub command: Command,
    /// The command `--help` is about; none for `cpl --help`.
    pub topic: Option<&'static str>,
    pub json: bool,
    /// `fmt --check`: report changes, write nothing.
    pub check: bool,
    pub release: bool,
    /// `run --steps N`: the engine stops after N steps.
    pub steps: Option<u64>,
    /// The paths as given: files, folders (`fmt`), `-` for stdin (`fmt`).
    pub paths: Vec<String>,
    /// `doc std`, or `doc` with no file: std's documentation.
    pub std: bool,
    /// `run`'s INPUT file; stdin when absent.
    pub input: Option<String>,
    /// Output of build, defaulting to the source with a .cpp extension.
    pub output: Option<String>,
    pub judge: Option<String>,
    pub checks: Option<cpl_api::JudgeChecks>,
    /// Each file [`crate::read`] took, in order, with why it could not be read.
    pub files: Vec<(String, Result<(), String>)>,
    /// `run`'s input, read to the end.
    pub stdin: Vec<u8>,
    /// Candidate output read by `judge`.
    /// The first seed and the number of new rounds of `stress`.
    pub seed: u64,
    pub cases: u64,
    /// The saved `stress-<seed>.in` cases of `stress`, path and text, in seed order.
    pub saved: Vec<(String, String)>,
    /// Whether `stress` samples the laws of the values a run builds: `--laws=off` skips them.
    pub laws: bool,
    pub candidate: Box<[u8]>,
    /// `run --grader FILE`: the judge's grader a program with `@grader` fns links (R10.1.3).
    pub grader: Option<String>,
}

impl Args {
    fn new(command: Command) -> Args {
        Args {
            command,
            topic: None,
            json: false,
            check: false,
            steps: None,
            release: false,
            paths: Vec::new(),
            input: None,
            output: None,
            judge: None,
            checks: None,
            std: false,
            files: Vec::new(),
            stdin: Vec::new(),
            seed: 1,
            cases: 100,
            saved: Vec::new(),
            laws: true,
            candidate: Box::default(),
            grader: None,
        }
    }

    pub fn parse(argv: &[String]) -> Result<Invocation, Usage> {
        let Some((first, rest)) = argv.split_first() else {
            return Err(usage("no command given", None));
        };
        let command = match first.as_str() {
            "--help" | "-h" | "help" => return help(rest).map(Box::new).map(Invocation::Report),
            "--version" | "-V" => Command::Version,
            "check" => Command::Check,
            "lint" => Command::Lint,
            "fix" => Command::Fix,
            "migrate" => Command::Migrate,
            "run" => Command::Run,
            "stress" => Command::Stress,
            "judge" => Command::Judge,
            "build" | "b" => Command::Build,
            "fmt" => Command::Fmt,
            "doc" => Command::Doc,
            "lsp" => {
                if rest.iter().any(|a| a == "--help" || a == "-h") {
                    let mut args = Args::new(Command::Help);
                    args.topic = Some("lsp");
                    return Ok(Invocation::Report(Box::new(args)));
                }
                // Editors pass `--stdio`, the transport `cpl lsp` always uses.
                return match rest.iter().find(|a| *a != "--stdio") {
                    None => Ok(Invocation::Lsp),
                    Some(a) => Err(no_option("lsp", a)),
                };
            }
            other => return Err(usage(format!("unknown command `{other}`"), None)),
        };
        let name = match command {
            Command::Check => "check",
            Command::Lint => "lint",
            Command::Fix => "fix",
            Command::Migrate => "migrate",
            Command::Run => "run",
            Command::Stress => "stress",
            Command::Judge => "judge",
            Command::Build => "build",
            Command::Fmt => "fmt",
            Command::Doc => "doc",
            _ => "--version",
        };
        let mut args = Args::new(command);
        let mut it = rest.iter();
        while let Some(a) = it.next() {
            use Command::*;
            match (command, a.as_str()) {
                (Version, a) => return Err(usage(format!("`--version` takes no `{a}`"), None)),
                (_, "--help" | "-h") => {
                    args.command = Help;
                    args.topic = Some(name);
                    return Ok(Invocation::Report(Box::new(args)));
                }
                (_, "--json") => args.json = true,
                (_, "--format") => match it.next().map(String::as_str) {
                    Some("json") => args.json = true,
                    Some(f) => {
                        return Err(usage(format!("no format `{f}`; it is `json`"), Some(name)))
                    }
                    None => return Err(usage("`--format` needs `json`", Some(name))),
                },
                (Run, "--release") => args.release = true,
                (Run | Build, "--checks") => {
                    use cpl_api::JudgeChecks::{All, None as Off, Traps};
                    if args.checks.is_some() {
                        return Err(usage("pass `--checks` once", Some(name)));
                    }
                    let level = it.next().map(String::as_str);
                    args.checks = [Off, Traps, All]
                        .into_iter()
                        .find(|c| Some(c.name()) == level);
                    if args.checks.is_none() {
                        return Err(usage("`--checks` needs none, traps or all", Some(name)));
                    }
                }
                (Build, "--judge") => {
                    if args.judge.is_some() {
                        return Err(usage("pass `--judge` once", Some(name)));
                    }
                    let judge = it
                        .next()
                        .filter(|j| !j.starts_with('-') && !j.is_empty())
                        .ok_or_else(|| usage("`--judge` needs a name", Some(name)))?;
                    args.judge = Some(judge.clone());
                }
                (Build, "-o") => {
                    if args.output.is_some() {
                        return Err(usage("pass `-o` once", Some(name)));
                    }
                    let output = it
                        .next()
                        .filter(|p| *p == "-" || !p.starts_with('-'))
                        .ok_or_else(|| usage("`-o` needs a path or `-`", Some(name)))?;
                    args.output = Some(output.clone());
                }
                (Fmt | Migrate, "--check") => args.check = true,
                (Stress, "--laws=off") => args.laws = false,
                (Stress, option @ ("--seed" | "--cases")) => {
                    let n = it.next().and_then(|n| n.parse().ok()).ok_or_else(|| {
                        usage(format!("{option} needs a whole number"), Some(name))
                    })?;
                    match option {
                        "--seed" => args.seed = n,
                        _ => args.cases = n,
                    }
                }
                (Run, "--grader") => {
                    if args.grader.is_some() {
                        return Err(usage("pass `--grader` once", Some(name)));
                    }
                    let grader = it
                        .next()
                        .filter(|p| !p.starts_with('-') && !p.is_empty())
                        .ok_or_else(|| {
                            usage("`--grader` needs the grader's C++ file", Some(name))
                        })?;
                    args.grader = Some(grader.clone());
                }
                (Run, "--steps") => match it.next().map(|n| n.parse::<u64>()) {
                    Some(Ok(n)) => args.steps = Some(n),
                    _ => return Err(usage("`--steps` needs a whole number", Some(name))),
                },
                (Fmt, "-") => args.paths.push(a.clone()),
                (_, o) if o.starts_with('-') => return Err(no_option(name, o)),
                _ => args.paths.push(a.clone()),
            }
        }
        match (command, args.paths.len()) {
            (Command::Migrate, 0) => args.paths.push(".".into()),
            (Command::Check | Command::Lint | Command::Fix | Command::Fmt, 0) => {
                return Err(usage(format!("`{name}` needs a file"), Some(name)))
            }
            (Command::Doc, _) if !args.json => {
                return Err(usage("`doc` writes JSON; pass `--format json`", Some(name)))
            }
            (Command::Doc, 0) => args.std = true,
            (Command::Doc, 1) if args.paths[0] == "std" => args.std = args.paths.pop().is_some(),
            (Command::Doc, _) if args.paths.iter().any(|p| p == "std") => {
                return Err(usage("`doc` takes `std` or files, not both", Some(name)))
            }
            (Command::Build, 1) => {
                args.output.get_or_insert_with(|| {
                    std::path::Path::new(&args.paths[0])
                        .with_extension("cpp")
                        .display()
                        .to_string()
                });
                if args.json && args.output.as_deref() == Some("-") {
                    return Err(usage("`--json` and `-o -` both need stdout", Some(name)));
                }
            }
            (Command::Build, _) => return Err(usage("`build` takes one file", Some(name))),
            (Command::Stress, count) if count != 1 => {
                return Err(usage("stress takes one file", Some(name)))
            }
            (Command::Judge, 3) => args.input = Some(args.paths[1].clone()),
            (Command::Judge, _) => {
                return Err(usage(
                    "`judge` takes a source, input and output file",
                    Some(name),
                ))
            }
            (Command::Run, 1) => {}
            (Command::Run, 2) => args.input = args.paths.pop(),
            (Command::Run, _) => {
                return Err(usage(
                    "`run` takes a file and an optional input file",
                    Some(name),
                ))
            }
            _ => {}
        }
        if args.command == Command::Run && args.checks.is_some() && !args.release {
            return Err(usage("run --checks requires --release", Some(name)));
        }
        if args.release && args.steps.is_some() {
            return Err(usage(
                "--steps requires the engine, omit --release",
                Some(name),
            ));
        }
        Ok(Invocation::Report(Box::new(args)))
    }
}

/// `cpl --help [--json] [COMMAND]`.
fn help(rest: &[String]) -> Result<Args, Usage> {
    let mut args = Args::new(Command::Help);
    for a in rest {
        match a.as_str() {
            "--json" => args.json = true,
            name => match crate::help::info(name) {
                Some(info) if args.topic.is_none() => args.topic = Some(info.name),
                _ => return Err(usage(format!("no command `{name}` to explain"), None)),
            },
        }
    }
    Ok(args)
}

fn usage(message: impl Into<String>, command: Option<&'static str>) -> Usage {
    Usage {
        message: message.into(),
        command,
    }
}

fn no_option(name: &'static str, option: &str) -> Usage {
    usage(
        format!("`{name}` has no option `{option}`; `cpl {name} --help` lists them"),
        Some(name),
    )
}
