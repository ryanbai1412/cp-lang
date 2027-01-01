//! `cpl-cases`: the case runner from the command line, as `cargo xtask cases` calls it.
//!
//! cpl-cases --bin BIN [--cxx] [--check|--bless] [--changed|--focused|--unbuilt] [--fresh] [PART,...]
//! cpl-cases merge [--bless] FILE...
//! cpl-cases worse BASE
//! cpl-cases diff [--all] [--limit N]
//! cpl-cases causes
//! cpl-cases why CASE --bin BIN
//! cpl-cases health [--limit N]
//! cpl-cases diags [--limit N]
//! cpl-cases front [--report|--measures] FILE...
//! cpl-cases front --bin BIN [--measures]
//! cpl-cases determinism --bin BIN [PART,...]
//! cpl-cases std-rename --bin BIN MODULE [PART,...]
//!
//! Runs the cases whose ids contain a PART (every case without one), or with `--changed` the
//! case files changed since origin/main, and records their rows in `tests/status.tsv`. A changed
//! case with no C++ row yet builds the changed cases' C++ too: CI's full run needs every row.
//! `--check` compares against both ledgers and writes results only under target/.
//! `--unbuilt` selects cases whose recorded front-end verdict is unbuilt.
//! `--focused` runs the pinned corpus of `tests/focused.txt` and fails over its budget
//! (check bench.focused-front).
//! `merge` records rows another run wrote instead, such as CI's shards' `status.tsv`
//! artifacts, which hold the C++ rows a local run never builds; given shards' `instances.tsv`,
//! it records their counts in `tests/instances.tsv` instead (check counter.instances), and given
//! their `times.tsv`, each case's cost in `tests/case-ms.tsv`, which the shards are dealt by
//! (check case.shards). `worse` fails when a commit in
//! BASE..HEAD makes a row of `tests/status.tsv` worse than its parent had it without that
//! commit's `tests/debt.toml` naming the row (check ratchet.per-commit), as CI's arch job runs it.
//! `diff` groups by cause (`cpl_cases::triage`) the rows the last run (`target/cpl-driver/`, or
//! `only/` when newer) got worse than `tests/status.tsv`, or with `--all` every failing row of
//! `tests/status.tsv`, as `cpl-triage/1` JSON lines; it exits 1 when there is a row. `causes`
//! lists the causes. `why` shows one case (`cpl_cases::why`); it exits 1 when a listed row fails.
//! `health` reports whether the last run's signals hold (`cpl_cases::health`): cases near
//! their time limit and cases whose verdict moved within one build; it exits 1 when one is flaky.
//! `diags` reports each diagnostic code's pinned cases (`cpl_cases::diags`), codes none pins first.
//! `front` reads runs' `front.tsv` files and prints the front-end p95 and max over all their
//! cases and the slowest five; it fails when either is over its budget or a case a warm worker
//! compiled has no time (check bench.corpus-front, `cargo xtask front`). `--report` only
//! prints, for CI's shards, whose dev builds share their runners with g++. `--measures` also
//! prints `measure<TAB>NAME<TAB>MS<TAB>BUDGET` rows and fails only on an untimed case, leaving
//! the budgets to `cargo xtask front`, which reads tests/debt.toml's `bench:` items.
//! `determinism` runs the cases twice, in two orders, and fails when any file they leave differs
//! (check case.determinism, nightly). `std-rename` runs them against std and against std with
//! MODULE renamed, and fails when a verdict moves (check arch.std-rename, nightly).

use cpl_cases::{run, Ledger};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("merge") {
        return merge(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("worse") {
        return match std::env::args().nth(2) {
            Some(base) => worse(&base),
            None => usage("worse needs the BASE commit"),
        };
    }
    if std::env::args().nth(1).as_deref() == Some("diff") {
        return diff(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("diags") {
        return diags(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("health") {
        return health(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("coverage") {
        return coverage(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("why") {
        return why(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("causes") {
        print!("{}", cpl_cases::triage::listed());
        return ExitCode::SUCCESS;
    }
    if std::env::args().nth(1).as_deref() == Some("fuzz") {
        return fuzz(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("reduce") {
        return reduce(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("opt") {
        return opt(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("shows") {
        return shows(std::env::args().skip(2).collect());
    }
    if std::env::args().nth(1).as_deref() == Some("gen") {
        let seed = std::env::args().nth(2).and_then(|s| s.parse().ok());
        let Some(seed) = seed else {
            return usage("gen needs a SEED");
        };
        print!("{}", cpl_cases::fuzz::gen::program(seed));
        return ExitCode::SUCCESS;
    }
    if std::env::args().nth(1).as_deref() == Some("front") {
        return front(std::env::args().skip(2).collect());
    }
    if let Some(mode @ ("determinism" | "std-rename")) = std::env::args().nth(1).as_deref() {
        return twice(mode, std::env::args().skip(2).collect());
    }
    let mut args = std::env::args().skip(1);
    let (mut bin, mut parts) = (None, Vec::new());
    let mut check = false;
    let mut unbuilt = false;
    let (mut cxx, mut bless, mut changed, mut fresh, mut focused) =
        (false, false, false, false, false);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--bin" => bin = args.next().map(PathBuf::from),
            "--cxx" => cxx = true,
            "--bless" => bless = true,
            "--check" => check = true,
            "--changed" => changed = true,
            "--fresh" => fresh = true,
            "--focused" => focused = true,
            "--unbuilt" => unbuilt = true,
            _ if a.starts_with("--") => return usage(&format!("unknown flag {a}")),
            _ => parts.push(a),
        }
    }
    let ledger = match (check, bless) {
        (true, true) => return usage("--check and --bless are mutually exclusive"),
        (true, false) => Ledger::Check,
        (false, _) => Ledger::recording(bless),
    };
    let Some(bin) = bin else {
        return usage("--bin names the cpl-harness under test");
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().expect("the checkout's root");
    if focused && (cxx || changed) {
        return usage("--focused is a front-end run of its own corpus: no --cxx or --changed");
    }
    if unbuilt && (changed || focused) {
        return usage("--unbuilt cannot be combined with --changed or --focused");
    }
    let listed = if unbuilt {
        let rows = cpl_cases::status::read(&root.join(run::STATUS));
        if rows.is_empty() {
            return usage("--unbuilt needs a populated tests/status.tsv");
        }
        Some(cpl_cases::status::unbuilt_checks(&rows))
    } else if focused {
        match run::focused(&root) {
            Ok(ids) => Some(ids),
            Err(e) => return usage(&e),
        }
    } else {
        changed.then(|| run::changed(&root))
    };
    if listed.as_ref().is_some_and(|ids| ids.is_empty()) {
        if unbuilt {
            println!("cpl-cases: no unbuilt checks in tests/status.tsv");
        } else {
            println!("cpl-cases: no case file changed since origin/main");
        }
        return ExitCode::SUCCESS;
    }
    let need_cxx = listed.as_ref().filter(|_| changed && !cxx);
    if let Some(case) = need_cxx.and_then(|ids| run::without_cxx(&root, ids)) {
        println!("cpl-cases: {case} has no C++ row yet; building the changed cases' C++ too");
        cxx = true;
    }
    run::init(run::Config {
        root,
        bin,
        cxx,
        keep: false,
        cache: !fresh,
    });
    let only = (!parts.is_empty()).then(|| parts.join(","));
    let shard = None;
    match run::record(&run::Record {
        only,
        listed,
        shard,
        ledger,
        focused,
    }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// `why CASE --bin BIN`: one case, its rows and a rerun alone.
fn why(args: Vec<String>) -> ExitCode {
    use cpl_cases::why::Why;
    let bin = (args.iter().position(|a| a == "--bin")).and_then(|i| args.get(i + 1));
    let case = (args.iter().enumerate())
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--bin"))
        .map(|(_, a)| a);
    let (Some(case), Some(bin)) = (case, bin) else {
        return usage("why needs CASE and --bin BIN");
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    match cpl_cases::why::why(&root, case, std::path::Path::new(bin)) {
        Why::Found(out, failing) => {
            print!("{out}");
            ExitCode::from(u8::from(failing))
        }
        Why::Unknown(why) => usage(&format!(
            "{why}: pass a case id, a part only one id holds, or a .cp file"
        )),
    }
}

/// `diags [--limit N]`: each diagnostic code's pinned cases (`cpl_cases::diags`).
fn diags(args: Vec<String>) -> ExitCode {
    let limit = match args.iter().position(|a| a == "--limit") {
        Some(i) => match args.get(i + 1).and_then(|n| n.parse().ok()) {
            Some(n) => n,
            None => return usage("--limit needs a number"),
        },
        None => 30,
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let rows = cpl_cases::status::read(&root.join("tests/status.tsv"));
    let codes: Vec<&str> = cpl_diag::REGISTRY.iter().map(|c| c.code.0).collect();
    cpl_cases::diags::report(&rows, &codes, limit)
        .iter()
        .for_each(|l| println!("{l}"));
    ExitCode::SUCCESS
}

/// `health [--limit N]`: the last run's near-limit and flaky cases (`cpl_cases::health`).
/// `--limit N`'s N, else `default`; `None` when N isn't a number.
fn limit(args: &[String], default: usize) -> Option<usize> {
    match args.iter().position(|a| a == "--limit") {
        Some(i) => args.get(i + 1).and_then(|n| n.parse().ok()),
        None => Some(default),
    }
}

/// The folder of the last case run, full or `--only`.
fn last_run(root: &std::path::Path) -> Option<PathBuf> {
    let last = ["target/cpl-driver", "target/cpl-driver/only"]
        .map(|d| root.join(d))
        .into_iter()
        .filter_map(|d| Some((d.join("id.txt").metadata().ok()?.modified().ok()?, d)))
        .max();
    last.map(|(_, d)| d)
}

fn coverage(args: Vec<String>) -> ExitCode {
    use cpl_cases::codecov::{fns, report, Run};
    let Some(rows) = limit(&args, 40) else {
        return usage("--limit needs a number");
    };
    let krate = args
        .iter()
        .position(|a| a == "--crate")
        .map(|i| args.get(i + 1));
    let krate = match krate {
        Some(None) => return usage("--crate needs a crate name"),
        Some(Some(k)) => Some(k.as_str()),
        None => None,
    };
    let Some(path) = args.first().filter(|a| !a.starts_with("--")) else {
        return usage("coverage needs the `cargo llvm-cov report --json` file");
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cov = match std::fs::read_to_string(path).map(|t| cpl_json::parse(&t)) {
        Ok(Ok(cov)) => cov,
        Ok(Err(e)) => return usage(&format!("{path}: {e}")),
        Err(e) => return usage(&format!("{path}: {e}")),
    };
    let Some(dir) = last_run(&root) else {
        return usage("no case run yet: run `cargo xtask coverage`");
    };
    let id = cpl_cases::ident::read(&dir);
    let now = cpl_cases::tree::of(&root, cpl_cases::HARNESS);
    let abs = root.canonicalize().unwrap_or(root.clone());
    let line = |file: &str, n: u64| {
        let text = std::fs::read_to_string(root.join(file)).unwrap_or_default();
        text.lines()
            .nth(n.saturating_sub(1) as usize)
            .unwrap_or("")
            .to_string()
    };
    let run = Run {
        id: &id,
        now: &now,
        line: &line,
    };
    let fns = fns(&cov, &abs.to_string_lossy());
    report(&fns, &run, krate, rows)
        .iter()
        .for_each(|l| println!("{l}"));
    ExitCode::SUCCESS
}

fn health(args: Vec<String>) -> ExitCode {
    use cpl_cases::health::{report, Run, FLAKY};
    let Some(rows) = limit(&args, 20) else {
        return usage("--limit needs a number");
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Some(dir) = last_run(&root) else {
        return usage("no case run yet: run `cargo xtask cases` first");
    };
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
    let (id, times, flaky) = (cpl_cases::ident::read(&dir), read("times.tsv"), read(FLAKY));
    let now = cpl_cases::tree::of(&root, cpl_cases::HARNESS);
    let run = Run {
        id: &id,
        times: &times,
        flaky: &flaky,
    };
    let out = report(&run, &now, run::LIMIT.as_millis() as u64, rows);
    out.iter().for_each(|l| println!("{l}"));
    ExitCode::from(u8::from(flaky.contains("cpl-flaky/1")))
}

/// `fuzz --bin HARNESS [--seed S] [--count N] [--for SECS] [--cxx] [--limit N]`: generated programs on
/// every backend, compared.
fn fuzz(args: Vec<String>) -> ExitCode {
    use cpl_cases::fuzz::{report, run, Cfg};
    let num = |flag: &str, default: u64| match args.iter().position(|a| a == flag) {
        None => Some(default),
        Some(i) => args.get(i + 1)?.parse().ok(),
    };
    let (Some(seed), Some(count), Some(secs), Some(rows)) = (
        num("--seed", 0),
        num("--count", 200),
        num("--for", 0),
        limit(&args, 20),
    ) else {
        return usage("--seed, --count, --for and --limit take a number");
    };
    let Some(bin) = args
        .iter()
        .position(|a| a == "--bin")
        .and_then(|i| args.get(i + 1))
    else {
        return usage("fuzz needs --bin HARNESS");
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().unwrap_or(root);
    let cxx = args.iter().any(|a| a == "--cxx");
    let cfg = Cfg {
        bin: bin.into(),
        dir: root.join("target/fuzz"),
        cxx,
        limit: run::LIMIT,
        until: (secs > 0).then(|| std::time::Instant::now() + std::time::Duration::from_secs(secs)),
    };
    if let Err(e) = std::fs::create_dir_all(&cfg.dir) {
        return usage(&format!("{}: {e}", cfg.dir.display()));
    }
    let (found, ran) = run(&cfg, seed..seed + count);
    let id = cpl_cases::ident::line(&root, cxx);
    report(&id, &cfg.dir, &found, (seed, ran, count), rows)
        .iter()
        .for_each(|l| println!("{l}"));
    ExitCode::from(u8::from(!found.is_empty()))
}

/// `reduce FILE FINDING --bin HARNESS` (`cpl_cases::shows`): the smallest program that still
/// shows the finding with no diagnostic code FILE's run lacks, written to `target/reduce/`.
fn reduce(args: Vec<String>) -> ExitCode {
    let Some(file) = args.first() else {
        return usage("reduce needs FILE and --has TEXT, --origin AT or --differ ON");
    };
    let Ok(text) = std::fs::read_to_string(file) else {
        return usage(&format!("{file}: unreadable"));
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().unwrap_or(root);
    let dir = root.join("target/reduce");
    let _ = std::fs::create_dir_all(&dir);
    let stem = std::path::Path::new(file)
        .file_stem()
        .map_or("case".into(), |s| s.to_string_lossy());
    let probe = dir.join(format!("{stem}.try.cp"));
    let mut finding = match cpl_cases::shows::Finding::parse(&args, probe.clone()) {
        Ok(f) => f,
        Err(why) => return usage(&format!("reduce {why}")),
    };
    finding.allow_only(&text);
    let found = cpl_cases::reduce::reduce(&text, &mut |t| finding.shown(t));
    let _ = std::fs::remove_file(&probe);
    let id = cpl_cases::ident::line(&root, finding.cxx());
    let out = dir.join(format!("{stem}.cp"));
    if let Some(r) = &found {
        if let Err(e) = cpl_cases::artifact::write(&out, &r.text) {
            return usage(&format!("{}: {e}", out.display()));
        }
    }
    let out = out.display().to_string();
    let got = found.as_ref().map(|r| (r, out.as_str()));
    let lines = cpl_cases::reduce::report(&id, file, &text, got);
    lines.iter().for_each(|l| println!("{l}"));
    ExitCode::from(u8::from(found.is_none()))
}

/// `shows FILE FINDING --bin HARNESS`: exit 1 when FILE's run shows the finding, 0 when not
/// (bisect's test of one commit's harness).
fn shows(args: Vec<String>) -> ExitCode {
    let Some(file) = args.first() else {
        return usage("shows needs FILE and --has TEXT, --origin AT or --differ ON");
    };
    let Ok(text) = std::fs::read_to_string(file) else {
        return usage(&format!("{file}: unreadable"));
    };
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/reduce");
    let _ = std::fs::create_dir_all(&dir);
    let probe = dir.join(format!("shows-{}.cp", std::process::id()));
    let finding = match cpl_cases::shows::Finding::parse(&args, probe.clone()) {
        Ok(f) => f,
        Err(why) => return usage(&format!("shows {why}")),
    };
    let shown = finding.shown(&text);
    let _ = std::fs::remove_file(&probe);
    ExitCode::from(u8::from(shown))
}

/// `opt FILE FINDING --bin HARNESS` (`xtask bisect FILE --opt`): the optimizer transform whose
/// run first shows the finding, from runs under `--opt-limit N`, as one `cpl-bisect/1` record.
fn opt(args: Vec<String>) -> ExitCode {
    use cpl_cases::shows::{first_breaking, Finding};
    let Some(file) = args.first() else {
        return usage("opt needs FILE and a finding");
    };
    let Ok(text) = std::fs::read_to_string(file) else {
        return usage(&format!("{file}: unreadable"));
    };
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/reduce");
    let _ = std::fs::create_dir_all(&dir);
    let probe = dir.join(format!("opt-{}.cp", std::process::id()));
    let mut limited: Vec<String> = args.clone();
    limited.extend(["--opt-limit".into(), String::new()]);
    let at = limited.len() - 1;
    let mut shows = |n: usize| -> Result<(bool, String), String> {
        limited[at] = n.to_string();
        let f = Finding::parse(&limited, probe.clone())?;
        let built = match (f.on, f.differ) {
            (("interp", _), Some((_, o))) => o,
            (("interp", _), None) => return Err("--on interp runs no optimizer".into()),
            ((_, o), _) => o,
        };
        let said = f.run(&text, built).stderr;
        Ok((f.shown(&text), said))
    };
    let transforms = |said: &str| -> Option<(usize, String)> {
        let line = said.lines().find(|l| l.contains("\"cpl-opt-limit/1\""))?;
        let v = cpl_json::parse(line).ok()?;
        let last = v
            .get("last")
            .and_then(|l| l.as_str())
            .unwrap_or("")
            .to_string();
        Some((v.get("transforms")?.as_u64()? as usize, last))
    };
    let ends = |why: &str| {
        println!("{{\"schema\":\"cpl-end/1\",\"records\":0,\"why\":{why:?}}}");
        ExitCode::from(2)
    };
    let all = match shows(usize::MAX) {
        Err(why) => return usage(&format!("opt {why}")),
        Ok((false, _)) => return ends("the run with every transform doesn't show the finding"),
        Ok((true, said)) => match transforms(&said) {
            Some((n, _)) => n,
            None => return ends("the harness doesn't take --opt-limit"),
        },
    };
    if !matches!(shows(0), Ok((false, _))) {
        let _ = std::fs::remove_file(&probe);
        return ends("the run with no transform already shows the finding");
    }
    let mut tried = 2;
    let k = first_breaking(all, &mut |n| {
        tried += 1;
        matches!(shows(n), Ok((true, _)))
    });
    let said = shows(k + 1).map(|s| s.1).unwrap_or_default();
    let _ = std::fs::remove_file(&probe);
    let at = transforms(&said).map(|t| t.1).unwrap_or_default();
    let item = at.rsplit_once(':').map_or(at.as_str(), |(f, _)| f);
    let next = format!("cargo xtask dump {file} --item '{item}' --after-all --diff");
    println!(
        "{{\"schema\":\"cpl-bisect/1\",\"transform\":{},\"of\":{all},\"at\":{at:?},\"tried\":{tried},\"next\":{next:?}}}",
        k + 1
    );
    println!("{{\"schema\":\"cpl-end/1\",\"records\":1}}");
    ExitCode::from(1)
}

/// `diff [--all] [--limit N]`: the rows to triage, grouped by cause.
fn diff(args: Vec<String>) -> ExitCode {
    use cpl_cases::{status, triage};
    let all = args.iter().any(|a| a == "--all");
    let limit = match args.iter().position(|a| a == "--limit") {
        Some(i) => match args.get(i + 1).and_then(|n| n.parse().ok()) {
            Some(n) => n,
            None => return usage("--limit needs a number"),
        },
        None => 20,
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let listed = status::read(&root.join("tests/status.tsv"));
    let run = ["target/cpl-driver", "target/cpl-driver/only"]
        .map(|d| root.join(d))
        .into_iter()
        .filter_map(|d| Some((d.join("status.tsv").metadata().ok()?.modified().ok()?, d)))
        .max();
    let (got, from, origins) = match (all, run) {
        (true, _) => (
            listed.clone(),
            "tests/status.tsv".to_string(),
            String::new(),
        ),
        (false, Some((_, d))) => (
            status::read(&d.join("status.tsv")),
            cpl_cases::ident::read(&d),
            std::fs::read_to_string(d.join(triage::ORIGINS)).unwrap_or_default(),
        ),
        (false, None) => {
            return usage("no run to diff: run `cargo xtask cases` first, or pass --all")
        }
    };
    let origins = triage::origins(&origins);
    let changed = (got.iter()).filter_map(|(key, now)| {
        let was = listed.get(key);
        let worse = match all {
            true => now.verdict != "pass",
            false => status::compare(was, now) == status::Change::Worse,
        };
        worse.then(|| triage::Changed {
            key,
            was: was.filter(|_| !all),
            now,
            origin: origins.get(key).map_or("", String::as_str),
        })
    });
    let groups = triage::groups(changed);
    match all {
        true => println!("{{\"schema\":\"cpl-id/1\",\"run\":{from:?}}}"),
        false => {
            println!("{from}");
            let now = cpl_cases::tree::of(&root, cpl_cases::HARNESS);
            let rerun = "cargo xtask cases --changed";
            cpl_cases::ident::stale(&from, &now, rerun).inspect(|s| println!("{s}"));
        }
    }
    print!("{}", triage::render(&groups, limit, !all));
    match groups.is_empty() {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

/// Records the rows of each FILE in `tests/status.tsv`: better and new passing rows always,
/// worse ones with `--bless` or a `tests/debt.toml` row.
fn merge(args: Vec<String>) -> ExitCode {
    use cpl_cases::status;
    let bless = args.iter().any(|a| a == "--bless");
    let (timed, args): (Vec<&String>, Vec<&String>) = (args.iter())
        .filter(|a| *a != "--bless")
        .partition(|a| a.ends_with("times.tsv"));
    let (counted, files): (Vec<&String>, Vec<&String>) =
        args.into_iter().partition(|a| a.ends_with("instances.tsv"));
    if files.is_empty() && counted.is_empty() && timed.is_empty() {
        return usage("merge needs the status, instances or times files to merge");
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !timed.is_empty() {
        if let Err(e) = merge_costs(&root, &timed) {
            return usage(&e);
        }
        if files.is_empty() && counted.is_empty() {
            return ExitCode::SUCCESS;
        }
    }
    if !counted.is_empty() {
        return merge_counts(&root, &counted, bless);
    }
    let path = root.join("tests/status.tsv");
    let mut got = status::Rows::new();
    for f in files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        match status::parse(&text) {
            Ok(rows) => got.extend(rows),
            Err(e) => return usage(&format!("{f}: {e}")),
        }
    }
    let listed = status::read(&path);
    let owed =
        status::owed(&std::fs::read_to_string(root.join("tests/debt.toml")).unwrap_or_default());
    let mut worse = 0;
    for (key, row) in &got {
        let held = status::baseline(&listed, key);
        if status::compare(held, row) == status::Change::Worse && !owed.contains(key) {
            let was = held.map_or("no row", |r| r.verdict.as_str());
            println!("worse: {key}: {was} -> {}: {}", row.verdict, row.note);
            worse += 1;
        }
    }
    let merged = status::merge(&listed, &got, &[], bless, &owed);
    let changed = (merged.iter())
        .filter(|(k, r)| listed.get(*k) != Some(*r))
        .count();
    if let Err(e) = status::write_ledger(&path, &merged) {
        return usage(&format!("{}: {e}", path.display()));
    }
    println!(
        "cpl-cases: {} rows read, {changed} written, {worse} worse{}",
        got.len(),
        if bless {
            " (written: --bless)"
        } else {
            " (kept out; --bless records them)"
        }
    );
    ExitCode::SUCCESS
}

/// Records shards' `times.tsv` in `tests/case-ms.tsv` (`cpl_cases::shard`, check case.shards):
/// each case timed gets its time rounded up to whole buckets, and a case no longer on disk drops.
fn merge_costs(root: &std::path::Path, files: &[&String]) -> Result<(), String> {
    use cpl_cases::shard::{self, COSTS};
    let mut costs = shard::read_costs(root)?;
    let was = costs.clone();
    let mut timed = 0;
    for f in files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        for (id, ms) in shard::parse_times(&text).map_err(|e| format!("{f}: {e}"))? {
            costs.insert(id, shard::bucket(ms));
            timed += 1;
        }
    }
    let on_disk: std::collections::BTreeSet<String> =
        run::all_cases(root).into_iter().map(|(id, _)| id).collect();
    costs.retain(|id, _| on_disk.contains(id));
    let changed = (costs.iter())
        .filter(|(id, ms)| was.get(*id) != Some(*ms))
        .count();
    let path = root.join(COSTS);
    cpl_cases::artifact::write(&path, shard::render_costs(&costs))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    println!("cpl-cases: {timed} cases timed, {changed} costs written");
    Ok(())
}

/// Records shards' `instances.tsv` rows in `tests/instances.tsv` (check counter.instances):
/// new and fallen rows always, grown ones with `--bless` or a `counter: CASE` debt row.
fn merge_counts(root: &std::path::Path, files: &[&String], bless: bool) -> ExitCode {
    use cpl_cases::counts;
    let mut got = counts::Rows::new();
    for f in files {
        let rows = match counts::read(std::path::Path::new(f)) {
            Ok(rows) => rows,
            Err(e) => return usage(&e),
        };
        for (case, counts) in rows {
            if got.insert(case.clone(), counts).is_some() {
                return usage(&format!("{f}: duplicate case `{case}` across shards"));
            }
        }
    }
    let on_disk: std::collections::BTreeSet<String> = cpl_cases::run::all_cases(root)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let grown = match counts::settle(root, &got, Ledger::recording(bless), |c| {
        on_disk.contains(c)
    }) {
        Ok(grown) => grown,
        Err(e) => return usage(&e),
    };
    grown.iter().for_each(|l| println!("worse: {l}"));
    println!("cpl-cases: {} cases read, {} grown", got.len(), grown.len());
    ExitCode::SUCCESS
}

/// Each commit in `base..HEAD` that touches `tests/status.tsv`, against its parent.
fn worse(base: &str) -> ExitCode {
    use cpl_cases::status;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(&root)
            .output();
        out.ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let range = format!("{base}..HEAD");
    let Some(commits) = git(&["rev-list", "--reverse", &range, "--", "tests/status.tsv"]) else {
        return usage(&format!("git rev-list {range} failed"));
    };
    let at = |rev: &str, file: &str| git(&["show", &format!("{rev}:{file}")]).unwrap_or_default();
    let mut bad = 0;
    for c in commits.lines() {
        let parent = format!("{c}^");
        let (Ok(old), Ok(new)) = (
            status::parse(&at(&parent, "tests/status.tsv")),
            status::parse(&at(c, "tests/status.tsv")),
        ) else {
            continue;
        };
        let owed = status::owed(&at(c, "tests/debt.toml"));
        for key in status::worsened(&old, &new, &owed) {
            let (was, now) = (&old[&key].verdict, &new[&key].verdict);
            println!(
                "worse: commit {}: {key}: {was} -> {now}",
                &c[..c.len().min(9)]
            );
            bad += 1;
        }
    }
    if bad > 0 {
        eprintln!(
            "cpl-cases: {bad} rows got worse with no tests/debt.toml row; fix the cause or add one"
        );
        return ExitCode::FAILURE;
    }
    println!("cpl-cases: no row got worse in {range}");
    ExitCode::SUCCESS
}

fn usage(why: &str) -> ExitCode {
    eprintln!("cpl-cases: {why}\nusage: cpl-cases --bin BIN [--cxx] [--check|--bless] [--changed|--focused|--unbuilt] [--fresh] [PART,...]\n       cpl-cases merge [--bless] FILE...\n       cpl-cases worse BASE\n       cpl-cases diff [--all] [--limit N]\n       cpl-cases causes\n       cpl-cases why CASE --bin BIN\n       cpl-cases health [--limit N]\n       cpl-cases diags [--limit N]");
    ExitCode::from(2)
}

/// `determinism` or `std-rename`: the cases run twice, compared.
fn twice(mode: &str, args: Vec<String>) -> ExitCode {
    let at = args.iter().position(|a| a == "--bin");
    let Some(bin) = at.and_then(|i| args.get(i + 1)).map(PathBuf::from) else {
        return usage(&format!("{mode} needs --bin BIN"));
    };
    let mut words = (args.iter().enumerate())
        .filter(|(i, _)| Some(*i) != at && Some(*i) != at.map(|a| a + 1))
        .map(|(_, a)| a.as_str());
    let module = match mode {
        "std-rename" => match words.next() {
            Some(m) => Some(m.to_string()),
            None => return usage("std-rename needs the MODULE to rename"),
        },
        _ => None,
    };
    let parts: Vec<&str> = words.collect();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().expect("the checkout's root");
    let cases: Vec<_> = (run::all_cases(&root).into_iter())
        .filter(|(id, _)| parts.is_empty() || parts.iter().any(|p| id.contains(p)))
        .collect();
    let out = root.join("target/cpl-driver").join(mode);
    run::init(run::Config {
        root: root.clone(),
        bin,
        cxx: false,
        keep: false,
        cache: false,
    });
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let (splits, unfinished) = match &module {
        None => cpl_cases::determinism::check(&cases, &out, workers),
        Some(m) => match cpl_cases::std_rename::check(&cases, &root, &out, m, workers) {
            Some(got) => got,
            None => return usage(&format!("std has no module {m}")),
        },
    };
    let why = match &module {
        None => "differs between two runs".to_string(),
        Some(m) => format!("differs once std.{m} is renamed"),
    };
    for s in &splits {
        println!("split: {}: {} {why}", s.id, s.file);
    }
    println!(
        "cpl-cases {mode}: {} cases, {} split, {unfinished} not finished by both runs",
        cases.len(),
        splits.len()
    );
    match splits.is_empty() {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

fn front(args: Vec<String>) -> ExitCode {
    let report = args.iter().any(|a| a == "--report");
    let measures = args.iter().any(|a| a == "--measures");
    let inputs: Vec<_> = args
        .iter()
        .map(String::as_str)
        .filter(|a| !["--report", "--measures"].contains(a))
        .collect();
    let rows = match inputs.as_slice() {
        ["--bin", bin] => {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .canonicalize()
                .unwrap();
            run::init(run::Config {
                root: root.clone(),
                bin: PathBuf::from(bin),
                cxx: false,
                keep: false,
                cache: false,
            });
            let rows = run::front::measure(&run::all_cases(&root));
            let path = root.join("target/cpl-driver/front.tsv");
            if let Err(e) = cpl_cases::artifact::write(&path, run::front::rows(&rows)) {
                return usage(&format!("front: {}: {e}", path.display()));
            }
            rows
        }
        files => match read_times(files) {
            Ok(rows) => rows,
            Err(e) => return usage(&format!("front: {e}")),
        },
    };
    show_times(rows, report, measures)
}

fn read_times(files: &[&str]) -> Result<Vec<run::front::Row>, String> {
    let mut texts = Vec::new();
    for f in files {
        texts.push(std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?);
    }
    run::front::parse_all(texts.iter().map(String::as_str))
}

fn show_times(rows: Vec<run::front::Row>, report: bool, measures: bool) -> ExitCode {
    let Some(front) = run::front::Front::of(&rows) else {
        return usage("front: no case times in the given files");
    };
    println!("{}\n", front.line());
    let slowest = run::front::rows(&rows);
    let shown = slowest.lines().filter(|l| !l.ends_with("\t-")).take(5);
    shown.for_each(|l| println!("- {} ms", l.replacen('\t', ": ", 1)));
    let untimed: Vec<&str> = (rows.iter())
        .filter(|r| r.0.is_none())
        .map(|r| r.1.as_str())
        .collect();
    if !untimed.is_empty() {
        println!(
            "\nuntimed (no completed compile timing): {}",
            untimed.join(", ")
        );
    }
    if measures {
        let (b95, bmax) = run::front::FRONT_MS;
        println!("\nmeasure\tcorpus-front.p95\t{}\t{b95}", front.p95);
        println!("measure\tcorpus-front.max\t{}\t{bmax}", front.max);
        return match front.untimed {
            0 => ExitCode::SUCCESS,
            _ => ExitCode::FAILURE,
        };
    }
    match report || front.passes() {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
