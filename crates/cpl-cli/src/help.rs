//! `cpl --help` and `cpl --version`: the table of the commands that exist (cli.md 10.1).
use crate::{Args, Exit, Report};
use cpl_build_id::VERSION;
use cpl_json::{obj, Value};

/// One command's entry, which `--help`, `--help --json` and the site's CLI pages read.
pub(crate) struct Info {
    pub name: &'static str,
    pub usage: &'static str,
    pub summary: &'static str,
    /// How the command asks for JSON, if it has JSON output.
    pub json: Option<&'static str>,
    pub help: &'static str,
}

pub(crate) const COMMANDS: &[Info] = &[
    Info {
        name: "check",
        usage: "cpl check [--json] FILE...",
        summary: "report every error and warning in the files",
        json: Some("--json"),
        help: "Checks each file through ownership and prints its diagnostics. Exits 1 if any file \
               has an error or cannot be read.",
    },
    Info {
        name: "lint",
        usage: "cpl lint [--json] FILE...",
        summary: "check files and suggest improvements",
        json: Some("--json"),
        help: "Reports unchanged variables, shadowed top-level bindings and repeated labels. Warnings leave the exit status at zero.",
    },
    Info {
        name: "fix",
        usage: "cpl fix [--json] FILE...",
        summary: "apply suggested fixes and report remaining errors",
        json: Some("--json"),
        help: "Applies each diagnostic's first suggested fix and checks the resulting files. Overlapping fixes wait for the next run.",
    },
    Info {
        name: "migrate",
        usage: "cpl migrate [--check] [--json] [PATH...]",
        summary: "update removed spellings in files and folders",
        json: Some("--json"),
        help: "Shows the changes and applies verified E0503 fixes to .cp files. Defaults to the current folder. With `--check` it writes nothing and exits 1 if a file would change.",
    },
    Info {
        name: "run",
        usage: "cpl run [--json] [--grader FILE] [--steps N | --release [--checks none|traps|all]] FILE [INPUT]",
        summary: "build a file and run it on INPUT, or on stdin",
        json: Some("--json"),
        help: "Runs the program on the engine. Exits 1 if it does not build, 3 if it traps, exits \
               nonzero or reaches the `--steps` limit, and 4 if it uses a form the compiler does \
               not build yet. A program with @grader fns links --grader FILE or a grader.cpp \
               beside it, and exits 2 with neither.",
    },
    Info {
        name: "stress",
        usage: "cpl stress [--seed N] [--cases N] [--json] FILE",
        summary: "compare a solution with its whole-program alternatives",
        json: Some("--json"),
        help: "Run the generator once per case and compare output with each @alt(program). Stops on the first difference. Defaults to 100 cases from seed 1.",
    },
    Info {
        name: "judge",
        usage: "cpl judge [--json] FILE INPUT OUTPUT",
        summary: "run a file's @check on candidate output",
        json: Some("--json"),
        help: "The checker reads INPUT with read and OUTPUT with read_output. Exits 0 for acceptance, 3 for rejection.",
    },
    Info {
        name: "build",
        usage: "cpl build [--judge NAME] [--checks none|traps|all] [--json] [-o PATH|-] FILE",
        summary: "write the judge's C++ file",
        json: Some("--json"),
        help: "Writes FILE with its extension changed to .cpp, or PATH with -o. Use -o - for C++ on stdout. Uses --judge, then // judge:, the project default, or generic. Checks default to `none`. Use `traps` for bounds, division and assertions or `all` for every local check.",
    },
    Info {
        name: "fmt",
        usage: "cpl fmt [--check] [--json] PATH...",
        summary: "lay out files in the one style",
        json: Some("--json"),
        help: "Formats each `.cp` file; a folder means its `.cp` files and `-` formats stdin to \
               stdout. With `--check` it writes nothing and exits 1 if a file would change.",
    },
    Info {
        name: "doc",
        usage: "cpl doc --format json [std | FILE...]",
        summary: "list the documented items of std or of the files",
        json: Some("--format json"),
        help: "Writes the modules, items, examples and links of std's documentation, or of each \
               file's, as JSON. Exits 1 if a file cannot be read.",
    },
    Info {
        name: "lsp",
        usage: "cpl lsp",
        summary: "serve the language server on stdio",
        json: None,
        help: "Speaks the Language Server Protocol on stdin and stdout, for editors.",
    },
];

pub(crate) fn info(name: &str) -> Option<&'static Info> {
    COMMANDS.iter().find(|c| c.name == name)
}

pub(crate) fn report(args: &Args) -> Report {
    let commands = args
        .topic
        .and_then(info)
        .map_or(COMMANDS, std::slice::from_ref);
    let mut text = String::new();
    if let [one] = commands {
        text.push_str(&format!("usage: {}\n\n{}\n", one.usage, one.help));
    } else {
        text.push_str("cpl, the CP Lang toolchain\n\nusage: cpl <command> [options]\n\n");
        for c in commands {
            text.push_str(&format!("  {:<7}{}\n", c.name, c.summary));
        }
        text.push_str(
            "\n`cpl <command> --help` explains one; `--json` on `--help` lists them as JSON.\n",
        );
    }
    let json = obj([
        (
            "commands",
            Value::Array(commands.iter().map(entry).collect()),
        ),
        ("version", VERSION.into()),
    ]);
    let mut r = Report::new(json, Exit::Ok);
    r.stdout = text.into_bytes();
    r
}

fn entry(c: &Info) -> Value {
    obj([
        ("name", c.name.into()),
        ("usage", c.usage.into()),
        ("summary", c.summary.into()),
        ("json", c.json.map_or(Value::Null, Into::into)),
        ("help", c.help.into()),
    ])
}

pub(crate) fn version() -> Report {
    let mut r = Report::new(obj([("version", VERSION.into())]), Exit::Ok);
    r.stdout = format!("cpl {VERSION}\n").into_bytes();
    r
}
