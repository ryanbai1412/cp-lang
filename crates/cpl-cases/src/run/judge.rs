//! A case's rows: its compile and each run judged against its header.

use super::*;
use crate::{header_input, header_values, parse_header, unquote, Expect};

/// The limit each of a case's runs gets: [`LIMIT`], or its `// timeout: <secs>` when that is
/// longer (a trap case that has to exhaust a budget first).
pub fn limit_of(text: &str) -> Duration {
    (header_values(text, "timeout:").iter())
        .filter_map(|v| v.parse().ok())
        .map(Duration::from_secs)
        .fold(LIMIT, Duration::max)
}

/// The query a case asks the harness to run.
#[derive(Clone, Copy, PartialEq)]
pub enum Ask<'a> {
    Run,
    Check,
    Cli(&'a str),
    ReadableCpp,
}

/// Plain checks and runs use the driver. Builds, checks with flags and formatter checks
/// need the public CLI streams and exit codes. Other tools need their own queries.
pub fn ask(tool: Option<&str>) -> Result<Ask<'_>, String> {
    let Some(args) = tool else {
        return Ok(Ask::Run);
    };
    let words: Vec<&str> = args.split_whitespace().filter(|w| *w != "{case}").collect();
    match words.as_slice() {
        // A release run is the C++ build, which every run is compared with.
        ["run"] | ["run", "--release"] => Ok(Ask::Run),
        ["run", "--release", "--checks", "all" | "none" | "traps"] => Ok(Ask::Cli(args)),
        // Every form runs as `run`'s do, then the engine again within N steps (`held_to`).
        ["run", "--steps", n] if n.parse::<u64>().is_ok() => Ok(Ask::Run),
        ["check"] => Ok(Ask::Check),
        ["stress", ..] => Ok(Ask::Cli(args)),
        ["judge", _, _] => Ok(Ask::Cli(args)),
        ["lint"] => Ok(Ask::Cli("lint")),
        ["lsp", "diagnostics" | "formatting" | "inlay" | "completion" | "definition" | "hover", ..] => {
            Ok(Ask::Cli(args))
        }
        ["check", flag] if flag.starts_with("--") => Ok(Ask::Cli(args)),
        ["fix" | "migrate"] | ["fmt", "--check"] | ["build", "-o", "-"] | ["build", "--json"] => {
            Ok(Ask::Cli(args))
        }
        ["build", "--judge", _, "-o", "-" | "/dev/null"] => Ok(Ask::Cli(args)),
        _ => Err(match facade_row(&words) {
            Some(row) => format!(
                "`cpl {args}`: Unbuilt facade query, row {row} of migration.md's stage 5 table"
            ),
            None => {
                format!("`cpl {args}`: a subcommand with no row in migration.md's stage 5 table")
            }
        }),
    }
}

/// The steps `// tool: run --steps N` holds a case's runs to.
pub fn steps_budget(tool: Option<&str>) -> Option<u64> {
    let words: Vec<&str> = tool?.split_whitespace().collect();
    let at = words.iter().position(|w| *w == "--steps")?;
    words.get(at + 1)?.parse().ok()
}

/// `rows` with the engine's run row failed where `cpl run --steps N` stops it at N. The budget
/// is in engine steps, the unit `cpl run` counts; the interpreter's forms count their own
/// (contract 7, `cpl_ir::session`), so they are held only to what `run` prints.
fn held_to(rows: &mut [Said], path: &Path, input: &[u8], steps: u64, limit: Duration) {
    let row = rows
        .iter_mut()
        .find(|r| r.stage == "run" && r.config == "engine");
    let Some(row) = row.filter(|r| r.verdict == "pass") else {
        return;
    };
    let ran = next(
        path,
        &["--engine", "--steps", &steps.to_string()],
        input,
        limit,
    );
    if ran.status != Some(0) {
        row.verdict = "wrong-output";
        row.detail = format!("`cpl run --steps {steps}`: {}", ran.stderr.trim());
    }
}

/// The row of handbook/design/next/migration.md's stage 5 table whose facade query a tool
/// case asks for, which names what blocks it and who owns it.
pub fn facade_row(words: &[&str]) -> Option<u8> {
    Some(match *words.first()? {
        "check" | "fix" => 1,
        "run" if words.contains(&"--trace") => 4,
        "run" | "test" | "watch" | "bench" => 2,
        "build" | "judge" | "submit" => 3,
        "explain" | "interact" | "replay" | "dap" => 4,
        "profile" | "cover" => 5,
        "stress" => 6,
        "lsp" | "doc" | "lint" => 7,
        _ => return None,
    })
}

/// `// key: ...` gives `key`.
pub fn header_key(line: &str) -> Option<&str> {
    let (key, _) = line.strip_prefix("//")?.trim_start().split_once(':')?;
    key.bytes()
        .all(|b| b.is_ascii_lowercase() || b == b'-')
        .then_some(key)
}

/// A verdict on the case's own file, from `cpl-driver --json`: the line its span starts on and
/// its code. A refusal, or a place in a library, is `None`.
pub fn on_the_program(diag: &cpl_json::Value) -> Option<(usize, &str)> {
    let (file, line, code) = placed(diag)?;
    (file == "program").then_some((line, code))
}

/// A coded diagnostic's module (`program` for the case's own text), line and code.
fn placed(diag: &cpl_json::Value) -> Option<(&str, usize, &str)> {
    let field = |k: &str| diag.get(k);
    field("refusal")?.is_null().then_some(())?;
    let line = field("start")?.get("line")?.as_u64()? as usize;
    Some((field("file")?.as_str()?, line, field("code")?.as_str()?))
}

/// Where a case wants its diagnostic, as a verdict's detail says it.
fn at(module: &str, line: usize) -> String {
    match module {
        "program" => format!("line {line}"),
        m => format!("line {line} of {m}"),
    }
}

/// A rejection's `--json` lines, and `ran` with what they say in place of them.
pub fn diagnosed(ran: Ran) -> (Ran, Vec<cpl_json::Value>) {
    if !matches!(ran.status, Some(1 | 4)) {
        return (ran, Vec::new());
    }
    let diags: Vec<_> = (ran.stdout.lines())
        .map(|l| cpl_json::parse(l).unwrap_or_else(|e| panic!("`{l}` is not a diagnostic: {e}")))
        .collect();
    let text = |d: &cpl_json::Value| {
        d.get("text")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string()
    };
    let stdout = diags.iter().map(|d| text(d) + "\n").collect();
    (Ran { stdout, ..ran }, diags)
}

/// `program:3:5:` gives `program`.
pub fn place_file(word: &str) -> Option<&str> {
    let (file, pos) = word.strip_suffix(':')?.split_once(':')?;
    (pos.split(':').count() == 2 && pos.split(':').all(|n| n.parse::<u32>().is_ok()))
        .then_some(file)
}

/// How one case fared, as one verdict: `pass`, `refused`, `masked` (refused beside a coded
/// verdict), or a finding such as `wrong-output`, and the detail.
pub fn verdict(path: &Path) -> (&'static str, String) {
    verdict_within(path, None)
}

/// [`verdict`], with runs stopped at `limit` rather than the case's own: [`TOOL_LIMIT`] where a
/// test compares verdicts and judges no case's time.
pub fn verdict_within(path: &Path, limit: Option<Duration>) -> (&'static str, String) {
    one_verdict(&rows_within(path, limit))
}

/// How one case fared, a row per (stage, config). A case whose rows all pass on its
/// `// expect:` passes only if what the deciding run printed is its `// output:`, when it
/// gives one: a failing text check marks the deciding (last) row.
pub fn rows_within(path: &Path, limit: Option<Duration>) -> Vec<Said> {
    let text = std::fs::read_to_string(path).unwrap();
    let (expect, ask, tool) = match request(&text) {
        Ok(request) => request,
        Err(row) => return vec![row],
    };
    let limit = limit.unwrap_or_else(|| limit_of(&text));
    let result = with_files(path, &text, |run_at| {
        let ask = if needs_judge_stack(run_at, &text, tool) {
            Ask::Cli("run --release")
        } else {
            ask
        };
        let case = CasePaths {
            original: path,
            run_at,
        };
        let (mut rows, printed, stdout) = judged(case, &text, expect, ask, limit);
        if let Some(steps) = steps_budget(tool) {
            held_to(&mut rows, run_at, &header_input(&text), steps, limit);
        }
        if text.contains("copies:") && one_verdict(&rows).0 == "pass" {
            if let Some(failure) = super::copies::check_count(run_at, &text, limit) {
                let last = rows.last_mut().expect("a case has a row");
                (last.verdict, last.detail) = (failure.verdict, failure.detail);
            }
        }
        (rows, printed, stdout)
    });
    let (mut rows, printed, stdout) = match result {
        Ok(result) => result,
        Err(row) => return vec![row],
    };
    // Text a case asks to see is judged once every row otherwise passes; a case that doesn't
    // keeps its rows, so a wrong-accept or wrong-reject stays wrong (shortcut audit S14).
    if one_verdict(&rows).0 != "pass" {
        return rows;
    }
    let asks_text = text
        .lines()
        .take_while(|l| l.starts_with("//"))
        .filter_map(header_key)
        .any(|k| ["has", "lacks"].contains(&k));
    if let Some((v, d)) = text_checks(&text, asks_text, &printed, &stdout) {
        let last = rows.last_mut().expect("a case has a row");
        (last.verdict, last.detail) = (v, d);
    }
    rows
}

/// A header the runner can act on. The front-end benchmark uses the same selection.
pub(super) fn request(text: &str) -> Result<(Expect, Ask<'_>, Option<&str>), Said> {
    let expect = parse_header(text).map_err(|e| check("bad-header", e))?;
    // A `// before:` tool writes files only a later tool reads, so one cpl-driver has is no step.
    if let Some(e) = (header_values(text, "before:").into_iter()).find_map(|b| ask(Some(b)).err()) {
        return Err(check("refused", format!("before: {e}")));
    }
    let tool = header_values(text, "tool:").first().copied();
    let ask = match header_values(text, "cpp:").as_slice() {
        [] => ask(tool).map_err(|e| check("refused", e))?,
        ["readable"] if tool.is_none() && expect == Expect::Ok => Ask::ReadableCpp,
        _ => {
            return Err(check(
                "bad-header",
                "use `// cpp: readable` with `ok` and no tool".into(),
            ))
        }
    };
    // Any rejection exits 1, so an `exit 1` case says which one it wants.
    let mut keys = text
        .lines()
        .take_while(|l| l.starts_with("//"))
        .filter_map(header_key);
    if expect == Expect::Exit(1) && keys.all(|k| k != "has") {
        let d = "exit 1 names no error: say which with a `// has:`";
        return Err(check("bad-header", d.into()));
    }
    if let Expect::Diag { code, .. } = &expect {
        if code == cpl_diag::codes::UNUSED_VALUE.0 && tool.is_none() {
            return Ok((expect, Ask::Cli("check"), tool));
        }
        if is_lint(code) && matches!(tool, None | Some("lint")) {
            if !cpl_diag::lint::BUILT
                .iter()
                .any(|built| built.code.0 == code)
            {
                return Err(check("refused", "a lint".into()));
            }
            return Ok((expect, Ask::Cli("lint"), tool));
        }
    }
    if let Ask::Cli(args) = ask {
        if args.starts_with("judge ") && matches!(expect, Expect::Exit(3)) {
            return Ok((expect, ask, tool));
        }
        if args.starts_with("run --release")
            && matches!(expect, Expect::Exit(3) | Expect::OkOutput(_))
        {
            return Ok((expect, ask, tool));
        }
        if !matches!(expect, Expect::Ok | Expect::Exit(0..=2)) {
            return Err(check(
                "bad-header",
                "CLI checks require ok or exit 0 through 2".into(),
            ));
        }
    } else if let (true, Some(args)) =
        (matches!((&expect, &ask), (Expect::Exit(2), Ask::Run)), tool)
    {
        // `cpl run` refusing its command line, as a program with `@grader` fns and no
        // `--grader` (R10.1.3), is the command line's status, so the CLI judges it.
        return Ok((expect, Ask::Cli(args), tool));
    } else if let Expect::Exit(n @ (2 | 4..)) = expect {
        return Err(check(
            "refused",
            format!("exit {n}: the command line's own status"),
        ));
    }
    Ok((expect, ask, tool))
}

pub(super) fn with_files<T>(
    path: &Path,
    text: &str,
    f: impl FnOnce(&Path) -> T,
) -> Result<T, Said> {
    with_files_in(&cfg().root, path, text, f)
}

/// Run a case beside its companion files, also for in-process tests that
/// have a checkout root but no harness binary or worker configuration.
pub fn with_files_in<T>(
    root: &Path,
    path: &Path,
    text: &str,
    f: impl FnOnce(&Path) -> T,
) -> Result<T, Said> {
    let scratch = scratch_dir(root, path, text).map_err(|e| check("bad-header", e))?;
    let run_at = scratch
        .as_ref()
        .map_or(path.to_path_buf(), |d| d.join(path.file_name().unwrap()));
    let result = f(&run_at);
    if let Some(d) = scratch {
        let _ = std::fs::remove_dir_all(d);
    }
    Ok(result)
}

/// The bare C++ comparison uses a large thread stack. A judge that
/// forbids threads needs the actual release runner and its process stack.
pub(super) fn needs_judge_stack(path: &Path, text: &str, tool: Option<&str>) -> bool {
    matches!(tool, Some("run --release" | "run --release {case}"))
        && !header_values(text, "judge:").is_empty()
        && cpl_judge::resolve(path, text, None).is_ok_and(|j| j.thread_stack.is_none())
}

/// What the deciding run printed against the header's `// has:`, `// lacks:`, `// output:` and
/// `// last:`. The first failure gives the verdict for the deciding row.
pub fn text_checks(
    text: &str,
    asks_text: bool,
    printed: &str,
    stdout: &str,
) -> Option<(&'static str, String)> {
    if asks_text {
        let has = header_values(text, "has:").into_iter().map(unquote);
        let lacks = header_values(text, "lacks:").into_iter().map(unquote);
        let missing: Vec<String> = has.filter(|w| !printed.contains(w.as_str())).collect();
        let extra: Vec<String> = lacks.filter(|n| printed.contains(n.as_str())).collect();
        let said = [("missing", missing), ("printed though lacked", extra)]
            .into_iter()
            .filter(|(_, ws)| !ws.is_empty())
            .map(|(how, ws)| format!("{how} {ws:?}"))
            .collect::<Vec<_>>();
        if !said.is_empty() {
            return Some(("wrong-output", said.join(", ")));
        }
    }
    if let Some(want) = header_values(text, "output:").first() {
        let want = unquote(want);
        if printed != want {
            return Some(("wrong-output", format!("wanted {want:?}, got {printed:?}")));
        }
    }
    if let Some(want) = header_values(text, "last:").first() {
        let want = unquote(want);
        let last = stdout.lines().last().unwrap_or("");
        if last != want {
            return Some((
                "wrong-output",
                format!("wanted last line {want:?}, got {last:?}"),
            ));
        }
    }
    None
}

/// A lint's expectation: an `L` code or a named lint such as `prefix_totals_list`.
pub fn is_lint(code: &str) -> bool {
    code.starts_with('L') || code.starts_with(|c: char| c.is_ascii_lowercase())
}

/// A case with `// file: PATH "TEXT"` lines runs from a scratch folder holding a copy of it
/// and those files, which its `cp.toml` and library modules are read from.
pub fn beside_its_files(path: &Path, text: &str) -> Result<Option<PathBuf>, String> {
    scratch_dir(&cfg().root, path, text)
}

fn scratch_dir(root: &Path, path: &Path, text: &str) -> Result<Option<PathBuf>, String> {
    let files = header_values(text, "file:");
    // A JSON build writes beside its input, and fix rewrites the input itself.
    if files.is_empty()
        && !header_values(text, "tool:").iter().any(|tool| {
            matches!(
                tool.split_whitespace().next(),
                Some("build" | "fix" | "migrate" | "stress")
            )
        })
    {
        return Ok(None);
    }
    let name: String = (path.components().rev().take(2))
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("-");
    let dir = root
        .join("target/cpl-driver/scratch")
        .join(format!("{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut source = String::new();
    for line in text.split_inclusive('\n') {
        if matches!(header_key(line), Some("rewritten" | "has" | "lacks")) {
            source.push('\n');
        } else {
            source.push_str(line);
        }
    }
    crate::artifact::write(dir.join(path.file_name().unwrap()), &source)
        .map_err(|e| e.to_string())?;
    for spec in files {
        let (rel, body) = (spec.split_once(char::is_whitespace))
            .ok_or("`// file:` needs a path and a quoted body")?;
        if rel.starts_with('/') || rel.split('/').any(|p| p == "..") {
            return Err(format!(
                "`// file: {rel}` must stay inside the scratch folder"
            ));
        }
        let at = dir.join(rel);
        std::fs::create_dir_all(at.parent().unwrap()).map_err(|e| e.to_string())?;
        crate::artifact::write(&at, unquote(body.trim())).map_err(|e| e.to_string())?;
    }
    Ok(Some(dir))
}

/// The verdict on the `// expect:` line alone, and what the run that decided it printed.
/// A form killed at the limit ran out of time: it gave no answer to disagree with, so the case
/// is a `timeout`, never a `split`.
pub fn killed(form: &str, ran: &Ran, limit: Duration) -> Option<(&'static str, String)> {
    let passed = format!("the {form} passed {} s", limit.as_secs());
    ran.status.is_none().then_some(("timeout", passed))
}

/// `killed`, for a case past the reference interpreter's depth cap: the depth the oracle reached
/// decides it, so a stand-in run killed at the limit leaves it `too-deep`, never a `timeout`
/// that comes and goes with the machine's load.
pub fn killed_past(
    deep: bool,
    form: &str,
    ran: &Ran,
    limit: Duration,
) -> Option<(&'static str, String)> {
    killed(form, ran, limit).map(|t| if deep { ("too-deep", String::new()) } else { t })
}

/// One row of a case's verdict: the stage asked of it, the implementation that answered, and
/// what it gave (a row of `tests/status.tsv`).
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub stage: &'static str,
    pub config: &'static str,
    pub verdict: &'static str,
    pub detail: String,
    /// The compiler line that made the row's first diagnostic (`crates/..:LINE`), or empty.
    pub origin: String,
}

/// The check stage's row: the compile, judged on the case's `// expect:`.
pub fn check(verdict: &'static str, detail: String) -> Said {
    Said {
        stage: "check",
        config: "next",
        verdict,
        detail,
        origin: String::new(),
    }
}

pub fn run(config: &'static str, verdict: &'static str, detail: String) -> Said {
    Said {
        stage: "run",
        config,
        verdict,
        detail,
        origin: String::new(),
    }
}

/// The order a case's rows decide its one verdict in, as the cascade before long format did:
/// the compile, then each form's agreement with the interpreter, then the interpreter's run
/// against the header.
pub const DECIDES: [(&str, &str); 5] = [
    ("check", "next"),
    ("run", "canonical"),
    ("run", "engine"),
    ("run", "cpp"),
    ("run", "interp"),
];

/// A case's one verdict: its first row in [`DECIDES`] order that doesn't pass.
pub fn one_verdict(rows: &[Said]) -> (&'static str, String) {
    let at = |r: &Said| DECIDES.iter().position(|d| *d == (r.stage, r.config));
    let mut rows: Vec<&Said> = rows.iter().collect();
    rows.sort_by_key(|r| at(r));
    (rows.iter())
        .find(|r| r.verdict != "pass")
        .map_or(("pass", String::new()), |r| (r.verdict, r.detail.clone()))
}

/// A rewrite requires a diagnostic with a structured edit. Once the
/// compiler offers one, a bad exit or a missing rewrite is a test failure.
fn missing_edit(path: &Path, input: &[u8], limit: Duration) -> bool {
    let (raw, diagnostics) = diagnosed(next(path, &["--check", "--json"], input, limit));
    raw.status == Some(1)
        && !diagnostics.is_empty()
        && diagnostics
            .iter()
            .all(|d| d.at(&["fixes"]).as_array() == Some(&[]))
}

fn check_rewrites(path: &Path, text: &str) -> Said {
    let wants = header_values(text, "rewritten:");
    if !wants.is_empty() {
        let output = match std::fs::read_to_string(path) {
            Ok(output) => output,
            Err(e) => return check("wrong-output", e.to_string()),
        };
        for wanted in wants.into_iter().map(unquote) {
            if !output.contains(&wanted) {
                return check("wrong-output", format!("missing rewrite {wanted:?}"));
            }
        }
    }
    check("pass", String::new())
}

fn diagnostic_result(
    command: &str,
    path: &Path,
    input: &[u8],
    limit: Duration,
    code: &str,
    module: &str,
    line: usize,
) -> (Vec<Said>, String, String) {
    let mut cmd = std::process::Command::new(&cfg().bin);
    cmd.args(["--cli", command, "--json"]).arg(path);
    let raw = run_within(cmd, input, limit);
    let report = cpl_json::parse(&raw.stdout).ok();
    let file = report
        .as_ref()
        .and_then(|r| r.get("files")?.as_array()?.first());
    let diagnostics = file.and_then(|f| f.get("diagnostics")?.as_array());
    let matches = |d: &cpl_json::Value| {
        module == "program"
            && d.get("code").and_then(|v| v.as_str()) == Some(code)
            && matches!(
                (raw.status, d.get("severity").and_then(|v| v.as_str())),
                (Some(0), Some("warning")) | (Some(1), Some("error"))
            )
            && d.get("start").and_then(|v| v.get("line")?.as_usize()) == Some(line)
    };
    let first = |s: &str| s.lines().next().unwrap_or("").to_string();
    let row = match (raw.status, diagnostics) {
        (None, _) => check("timeout", format!("{command} timed out")),
        (Some(0 | 1), Some(ds))
            if ds.iter().any(matches)
                && ds
                    .iter()
                    .filter(|d| d.get("severity").and_then(|v| v.as_str()) == Some("error"))
                    .all(matches) =>
        {
            check("pass", String::new())
        }
        (Some(0), Some(_)) => check(
            "wrong-accept",
            format!("wanted {code} on {}", at(module, line)),
        ),
        (Some(1), _) => check("wrong-reject", first(&raw.stdout)),
        _ => check("crash", first(&raw.stderr)),
    };
    (vec![row], raw.stdout.clone(), raw.stdout)
}

/// A case's rows, what its deciding run printed, and that run's stdout. Every form runs, so a
/// case says how each one fared, not only the first that failed.
pub fn judged(
    case: CasePaths<'_>,
    text: &str,
    expect: Expect,
    ask: Ask<'_>,
    limit: Duration,
) -> (Vec<Said>, String, String) {
    let path = case.run_at;
    let input = header_input(text);
    // The CLI's JSON report is public output. Keep both streams intact for
    // text assertions and compare the process status, including usage errors.
    if let Ask::Cli(args) = ask {
        if let Some(query) = args.strip_prefix("lsp ") {
            return lsp::query(query, text, limit);
        }
        if args == "fix"
            && !header_values(text, "rewritten:").is_empty()
            && missing_edit(path, &input, limit)
        {
            let row = check("refused", "diagnostics offer no rewrite".into());
            return (vec![row], String::new(), String::new());
        }
        if let Expect::Diag { code, module, line } = &expect {
            return diagnostic_result(args, path, &input, limit, code, module, *line);
        }
        let mut cmd = std::process::Command::new(&cfg().bin);
        cmd.arg("--cli");
        for word in args.split_whitespace() {
            if word == "{case}" {
                cmd.arg(path);
            } else if let Some(file) = word.strip_prefix("{dir}/") {
                cmd.arg(path.with_file_name(file));
            } else {
                cmd.arg(word);
            }
        }
        if !args.split_whitespace().any(|w| w == "{case}") {
            cmd.arg(path);
        }
        let raw = run_within(cmd, &input, limit);
        let wanted = match expect {
            Expect::Exit(n) => n,
            _ => 0,
        };
        let row = match raw.status {
            None => check("timeout", format!("the CLI passed {} s", limit.as_secs())),
            Some(0) if matches!(&expect, Expect::OkOutput(want) if raw.stdout.trim_end_matches('\n') != want) => {
                check(
                    "wrong-output",
                    format!("wanted {expect:?}, got {:?}", raw.stdout),
                )
            }
            Some(n) if n == wanted => check_rewrites(path, text),
            Some(4) => check("refused", raw.stderr.lines().next().unwrap_or("").into()),
            Some(1) if has_refusal(&raw.stderr) => {
                check("masked", raw.stderr.lines().next().unwrap_or("").into())
            }
            Some(n) => check(
                "wrong-output",
                format!(
                    "wanted exit {wanted}, got {n}: {}",
                    raw.stderr.lines().next().unwrap_or("")
                ),
            ),
        };
        // The submitted file embeds the input, including the assertions themselves.
        let output = cli_output(args, &raw.stdout);
        return (vec![row], format!("{output}{}", raw.stderr), raw.stdout);
    }
    let forms = (ask == Ask::Run).then(|| Forms::new(case, &input, limit));
    if let Some(forms) = &forms {
        if forms.read("cpp-only").is_some() {
            let mut rows = vec![check("pass", String::new())];
            if !cfg().cxx {
                return (rows, String::new(), String::new());
            }
            let built = match cpp_ran(path, text, &input, forms, limit) {
                Ok((built, _)) => built,
                Err(failure) => {
                    rows.push(failure);
                    return (rows, String::new(), String::new());
                }
            };
            let (v, detail) = match built.status {
                Some(0 | 3) => met(&expect, &built, "pass"),
                Some(code) => ("wrong-output", format!("C++ exited with {code}")),
                None => ("timeout", format!("C++ passed {} s", limit.as_secs())),
            };
            rows.push(run("cpp", v, detail));
            return (
                rows,
                format!("{}{}", built.stdout, built.stderr),
                built.stdout,
            );
        }
    }
    let raw = match &forms {
        Some(forms) => forms.raw(),
        None if ask == Ask::ReadableCpp => next(path, &["--release", "--cpp"], &input, limit),
        None => next(path, &["--check", "--json"], &input, limit),
    };
    let (raw, diags) = match ask {
        Ask::Cli(..) | Ask::ReadableCpp => (raw, Vec::new()),
        Ask::Run | Ask::Check => diagnosed(raw),
    };
    // Past the reference interpreter's depth cap (exit 5) no oracle run exists: the engine stands
    // in for it, compared against the C++ alone, and the case is `too-deep`, never a pass.
    let deep = raw.status == Some(5);
    let (raw, diags) = match &forms {
        Some(forms) if deep => diagnosed(forms.form("engine", &["--engine"])),
        _ => (raw, diags),
    };
    let origin = origin_of(&diags);
    let (mut rows, printed, stdout) = decide(
        case, text, expect, ask, limit, &input, forms, raw, &diags, deep,
    );
    for r in rows.iter_mut().filter(|r| r.stage == "check") {
        r.origin.clone_from(&origin);
    }
    (rows, printed, stdout)
}

/// The compiler line behind a rejection: its first diagnostic on the program's own file, else
/// its first diagnostic.
pub fn origin_of(diags: &[cpl_json::Value]) -> String {
    let first = diags.iter().find(|d| on_the_program(d).is_some());
    (first.or(diags.first()))
        .and_then(|d| d.get("origin")?.as_str())
        .unwrap_or("")
        .to_string()
}

/// [`judged`]'s rows from the deciding run and its diagnostics.
#[allow(clippy::too_many_arguments)]
fn decide(
    case: CasePaths<'_>,
    text: &str,
    expect: Expect,
    ask: Ask<'_>,
    limit: Duration,
    input: &[u8],
    forms: Option<Forms<'_>>,
    raw: Ran,
    diags: &[cpl_json::Value],
    deep: bool,
) -> (Vec<Said>, String, String) {
    let path = case.run_at;
    let first = |s: &str| s.lines().next().unwrap_or("").to_string();
    let alone = |said: Said| (vec![said], String::new(), String::new());
    let interp = if deep { "engine" } else { "interpreter" };
    if let Some((v, d)) = killed_past(deep, interp, &raw, limit) {
        let mut rows = vec![check(v, d)];
        if let (false, Some(forms)) = (deep, &forms) {
            rows.extend(past_the_oracle(path, text, input, &expect, forms, limit));
        }
        return (rows, String::new(), String::new());
    }
    match raw.status {
        None => unreachable!("a killed run is judged above"),
        // A refusal beside a coded verdict on the program hides that verdict: the case is
        // `masked`, refused for the lists but counted apart.
        Some(4) if diags.iter().any(|d| on_the_program(d).is_some()) => {
            return alone(check("masked", first(&raw.stdout)))
        }
        Some(4) => return alone(check("refused", first(&raw.stdout))),
        Some(0 | 1 | 3) => {}
        Some(n) => {
            let d = format!("the interpreter exited {n}: {}", first(&raw.stderr));
            return alone(check("crash", d));
        }
    }
    let printed = format!("{}{}", raw.stdout, raw.stderr);
    let passed = if deep { "too-deep" } else { "pass" };
    let on_line = |module: &str, code: &str, line: usize| {
        diags
            .iter()
            .any(|d| placed(d) == Some((module, line, code)))
    };
    if raw.status == Some(1) {
        let said = match &expect {
            // A trap the checker finds when it works out a constant (R01.6.1).
            Expect::Diag { code, module, line } if on_line(module, code, *line) => {
                let d = (diags.iter()).find(|d| placed(d) == Some((module, *line, code)));
                let field = |k: &str| d.and_then(|d| d.get(k)?.as_str());
                let message = field("message").unwrap_or("");
                check(passed, crate::diags::pinned(code, message, field("help")))
            }
            Expect::Trap { code, line } if on_line("program", code, *line) => {
                check(passed, String::new())
            }
            Expect::Exit(1) => check(passed, String::new()),
            Expect::Diag { code, module, line } => check(
                "wrong-error",
                format!(
                    "wanted {code} on {}, got: {}",
                    at(module, *line),
                    first(&raw.stdout)
                ),
            ),
            _ => check("wrong-reject", first(&raw.stdout)),
        };
        return (vec![said], printed, raw.stdout.clone());
    }
    match &expect {
        Expect::Diag { code, module, line } => {
            let d = format!(
                "wanted {code} on {}, ran and printed: {}",
                at(module, *line),
                first(&raw.stdout)
            );
            return alone(check("wrong-accept", d));
        }
        Expect::Exit(1) => return alone(check("wrong-accept", "wanted exit 1".into())),
        Expect::Trap { .. } | Expect::Exit(3) if ask != Ask::Run => {
            let d = "a trap asked of a command that runs nothing".into();
            return alone(check("wrong-output", d));
        }
        Expect::Ok | Expect::Exit(0) if ask != Ask::Run => {
            return (
                vec![check(passed, String::new())],
                printed,
                raw.stdout.clone(),
            )
        }
        _ => {}
    }
    let mut rows = vec![check("pass", String::new())];
    let forms = forms.unwrap_or_else(|| Forms::new(case, input, limit));
    let same =
        |a: &Ran, b: &Ran| a.status == b.status && a.stdout == b.stdout && a.stderr == b.stderr;
    // Event streams are a full run's (`--cxx`), like the C++ rows: a front-end run skips them.
    let traced = cfg().cxx;
    let raw_events = (!deep && traced)
        .then(|| forms.events("raw", "--raw"))
        .flatten();
    let agrees =
        |config, form: &str, ran: &Ran, events: Option<String>| match killed(form, ran, limit) {
            Some((v, d)) => run(config, v, d),
            None if same(&raw, ran) => match (&raw_events, events) {
                (Some(a), Some(b)) if *a != b => run(config, "split", events_split(form, a, &b)),
                (Some(_), Some(_)) => run(config, "pass", String::new()),
                _ if !traced => run(config, "pass", String::new()),
                _ => run(
                    config,
                    "pass",
                    format!("{form}: events uncompared: traced past budget"),
                ),
            },
            None => run(
                config,
                "split",
                format!(
                    "{form}: exit {:?}: {} {}",
                    ran.status,
                    first(&ran.stdout),
                    first(&ran.stderr)
                ),
            ),
        };
    if !deep {
        let canon = forms.form("canonical", &["--canonical"]);
        let events = traced
            .then(|| forms.events("canonical", "--canonical"))
            .flatten();
        rows.push(agrees("canonical", "canonical IR", &canon, events));
        let engine = forms.form("engine", &["--engine"]);
        rows.push(agrees(
            "engine",
            "engine",
            &engine,
            traced.then(|| forms.events("engine", "--engine")).flatten(),
        ));
    }
    // C++ only when asked (`CPL_NEXT_CXX`): its g++ build is most of a run's time.
    if cfg().cxx {
        rows.push(cpp_row(path, text, input, &forms, &raw, deep, limit));
    }
    let (v, d) = met(&expect, &raw, passed);
    rows.push(run("interp", v, d));
    (rows, printed, raw.stdout.clone())
}

/// How `ran` answers the header's `expect`: `passed` when it ends as the header says.
pub fn met(expect: &Expect, ran: &Ran, passed: &'static str) -> (&'static str, String) {
    let first = |s: &str| s.lines().next().unwrap_or("").to_string();
    let trapped = ran.status == Some(3);
    let trap = || first(trap_line(&ran.stderr));
    match expect {
        Expect::Ok | Expect::Exit(0) if !trapped => (passed, String::new()),
        Expect::OkOutput(want) if !trapped && ran.stdout.trim_end_matches('\n') == want => {
            (passed, String::new())
        }
        Expect::Exit(3) if trapped => (passed, String::new()),
        Expect::OkOutput(want) if !trapped => (
            "wrong-output",
            format!("wanted {want:?}, got {:?}", ran.stdout),
        ),
        Expect::Ok | Expect::Exit(0) | Expect::OkOutput(_) => ("wrong-trap", trap()),
        Expect::Trap { code, line } if trapped => {
            let at = format!("trap: {code}: line {line}:");
            match ran.stderr.lines().any(|l| l.starts_with(&at)) {
                true => (passed, String::new()),
                false => (
                    "wrong-trap",
                    format!(
                        "wanted {code} on line {line}, got: {}",
                        trap_line(&ran.stderr)
                    ),
                ),
            }
        }
        Expect::Trap { code, line } => (
            "wrong-output",
            format!("wanted {code} on line {line}, ran to the end"),
        ),
        Expect::Exit(3) => ("wrong-output", "wanted a trap, ran to the end".into()),
        Expect::Diag { .. } | Expect::Exit(_) => {
            ("wrong-output", "an expectation settled above".into())
        }
    }
}

/// The rows of a case the reference interpreter ran past `limit` on, beside its `timeout`: with no
/// oracle run to agree with, the engine and, in a full run, the C++ each run in a process of
/// their own and answer to the header alone, so a backend that breaks or slows on a slow case
/// still shows. A header that wants a rejection was settled by the compile, which ran.
pub fn past_the_oracle(
    path: &Path,
    text: &str,
    input: &[u8],
    expect: &Expect,
    forms: &Forms,
    limit: Duration,
) -> Vec<Said> {
    if matches!(expect, Expect::Diag { .. } | Expect::Exit(1)) {
        return Vec::new();
    }
    let answer = |config, form, ran: &Ran| match killed(form, ran, limit) {
        Some((v, d)) => run(config, v, d),
        None => {
            let (v, d) = met(expect, ran, "pass");
            run(config, v, d)
        }
    };
    let flags = ["--engine"];
    let engine = match forms.read("engine.code") {
        Some(_) => forms.form("engine", &flags),
        None => next(path, &flags, input, limit),
    };
    let mut rows = vec![answer("engine", "engine", &engine)];
    if cfg().cxx {
        rows.push(match cpp_ran(path, text, input, forms, limit) {
            Ok((built, _)) => answer("cpp", "C++", &built),
            Err(no_cxx) => no_cxx,
        });
    }
    rows
}

/// The C++ row: the build, run (beside its interactor, if it has one), agreeing with the
/// interpreter on what it printed and how it ended.
pub fn cpp_row(
    path: &Path,
    text: &str,
    input: &[u8],
    forms: &Forms,
    raw: &Ran,
    deep: bool,
    limit: Duration,
) -> Said {
    let first = |s: &str| s.lines().next().unwrap_or("").to_string();
    let (built, interactor) = match cpp_ran(path, text, input, forms, limit) {
        Ok(ran) => ran,
        Err(no_cxx) => return no_cxx,
    };
    if let Some((v, d)) = killed_past(deep, "C++", &built, limit) {
        return run("cpp", v, d);
    }
    // Built as C++ the two sides say no verdict, only how each ended: interactor_entry.rs holds
    // the runners to one verdict, so here the C++ agrees on what the solution printed and the end.
    let agree = match interactor {
        true => (raw.status, &raw.stdout) == (built.status, &built.stdout),
        false => comparable_end(raw) == comparable_end(&built),
    };
    match agree {
        true => run("cpp", "pass", String::new()),
        false => run(
            "cpp",
            "split",
            format!(
                "C++: exit {:?}: {} {}",
                built.status,
                first(&built.stdout),
                first(&built.stderr)
            ),
        ),
    }
}

/// A trap's call stack and notes (its locals, the library line it ran) come from the
/// engines' frames and events; generated C++ keeps no frames.
pub fn comparable_end(r: &Ran) -> (Option<i32>, &str, Vec<&str>) {
    let lines = r
        .stderr
        .lines()
        .filter(|l| !l.starts_with("call stack: ") && !l.starts_with("note: "));
    (r.status, &r.stdout, lines.collect())
}

/// The C++ build of the case and its run, beside its interactor if it has one (then `true`), or
/// the `no-cxx` row a build that failed leaves.
fn cpp_ran(
    path: &Path,
    text: &str,
    input: &[u8],
    forms: &Forms,
    limit: Duration,
) -> Result<(Ran, bool), Said> {
    let flags = [&CXX_FLAGS[..], &["c++"]].concat();
    let no_cxx = |e: String| {
        run(
            "cpp",
            "no-cxx",
            e.lines().take(4).collect::<Vec<_>>().join(" | "),
        )
    };
    let bin = cxx::build(forms.cpp().as_bytes(), &flags)
        .map_err(no_cxx)?
        .0;
    let judge = cpl_judge::resolve(path, text, None).ok();
    let interactor = forms.judge_cpp();
    let built = match &interactor {
        Some(j) => {
            let (judge, _) = cxx::build(j.as_bytes(), &flags).map_err(no_cxx)?;
            run_judged(&bin, &judge, &forms.dir.join("in"), limit)
        }
        None => run_kept_on(&bin, judge.as_ref(), input, limit),
    };
    Ok((built, interactor.is_some()))
}

/// Where a form's event stream first leaves the interpreter's.
fn events_split(form: &str, raw: &str, other: &str) -> String {
    let (mut a, mut b) = (raw.lines(), other.lines());
    let mut at = 1;
    loop {
        match (a.next(), b.next()) {
            (None, None) => return format!("{form}: events end apart from the interpreter's"),
            (x, y) if x == y => at += 1,
            (x, y) => {
                let (x, y) = (x.unwrap_or("(end)"), y.unwrap_or("(end)"));
                return format!("{form}: event {at}: {y}, the interpreter's {x}");
            }
        }
    }
}

/// The line saying how a run trapped: `trap: CODE: line N: message`.
pub fn trap_line(stderr: &str) -> &str {
    stderr
        .lines()
        .find(|l| l.starts_with("trap: "))
        .unwrap_or("")
}

// The CLI exits 1 when a refusal and ordinary errors occur together.
fn has_refusal(stderr: &str) -> bool {
    stderr.lines().any(|line| {
        line.strip_prefix("error[")
            .and_then(|s| s.split_once("]:"))
            .and_then(|(code, _)| cpl_diag::lookup(code))
            .is_some_and(|info| cpl_diag::registry::unbuilt(info.code))
    })
}

fn cli_output<'a>(args: &str, stdout: &'a str) -> &'a str {
    if args.split_whitespace().next() == Some("build") {
        return stdout
            .strip_prefix("/*\n")
            .and_then(|body| body.split_once("*/\n"))
            .map_or(stdout, |(_, cpp)| cpp);
    }
    stdout
}

#[test]
fn build_assertions_cannot_match_their_own_source_header() {
    let file = "/*\n// has: secret\n*/\nint main() {}";
    assert_eq!(cli_output("build -o -", file), "int main() {}");
    assert_eq!(cli_output("fmt --check", file), file);
}
