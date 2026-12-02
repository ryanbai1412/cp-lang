//! `cpl-cases why CASE --bin BIN`: everything known about one case in one call (signals.md 6):
//! its expectation, each listed and last-run row with its cause and fix, and the case rerun
//! alone with each diagnostic's code, line and the compiler line that made it.
use crate::header::{header_input, parse_header, Expect};
use crate::status::{self, Rows};
use crate::triage::{cause_of, quote, Seen};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long the rerun may take before it counts as a timeout.
const WITHIN: Duration = Duration::from_secs(30);
/// How many diagnostics the rerun shows.
const DIAGS: usize = 10;

pub enum Why {
    /// The records, and whether a row of the case fails.
    Found(String, bool),
    /// No case or several matched: what to pass instead.
    Unknown(String),
}

pub fn why(root: &Path, case: &str, bin: &Path) -> Why {
    let all = crate::run::all_cases(root);
    let file = [Path::new(case).to_path_buf(), root.join(case)]
        .into_iter()
        .find(|p| p.is_file() && case.ends_with(".cp"));
    let named = file.map(|p| {
        let id = p.strip_prefix(root).unwrap_or(&p).display().to_string();
        (id, p)
    });
    let matched: Vec<&(String, std::path::PathBuf)> =
        match (&named, all.iter().find(|(id, _)| id == case)) {
            (Some(f), _) => vec![f],
            (None, Some(c)) => vec![c],
            (None, None) => all.iter().filter(|(id, _)| id.contains(case)).collect(),
        };
    let (id, path) = match matched.as_slice() {
        [one] => (&one.0, &one.1),
        [] => return Why::Unknown(format!("no case id holds `{case}`")),
        many => {
            let ids: Vec<&str> = many.iter().take(10).map(|(id, _)| id.as_str()).collect();
            return Why::Unknown(format!(
                "{} cases match `{case}`: {}",
                many.len(),
                ids.join(", ")
            ));
        }
    };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let listed = status::read(&root.join("tests/status.tsv"));
    let last = status::read(&root.join("target/cpl-driver/status.tsv"));
    let last_id = crate::ident::read(&root.join("target/cpl-driver"));
    let now = crate::build_id::of(root, crate::HARNESS);
    let last_stale = crate::ident::stale(&last_id, &now, "cargo xtask cases --changed");
    let (id_line, rerun, code) = rerun(bin, path, &text);
    let mut failing = false;
    let mut passed = false;
    let rows: Vec<String> = [("listed", &listed), ("last_run", &last)]
        .into_iter()
        .flat_map(|(from, rows): (&str, &Rows)| {
            let rows = rows.iter().filter(|(k, _)| &k.case == id);
            rows.map(move |(k, r)| (from, k, r))
        })
        .map(|(from, k, r)| {
            failing |= from == "listed" && r.verdict != "pass";
            passed |= from == "listed" && r.verdict == "pass";
            let s = Seen { stage: &k.stage, verdict: &r.verdict, note: &r.note, origin: "" };
            let (cause, fix) = cause_of(&s).map_or(("null".into(), "null".into()), |c| {
                (quote(c.id), quote(c.fix))
            });
            format!(
                "{{\"from\":{},\"stage\":{},\"config\":{},\"verdict\":{},\"note\":{},\"cause\":{cause},\"fix\":{fix}}}",
                quote(from),
                quote(&k.stage),
                quote(&k.config),
                quote(&r.verdict),
                quote(&r.note)
            )
        })
        .collect();
    let rel = path
        .strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string();
    let first = text.lines().next().unwrap_or("");
    let expect = (first.trim_start_matches("//").trim())
        .strip_prefix("expect:")
        .map(str::trim);
    let good = passed.then(|| listed_at(root)).flatten();
    let mut next = vec![
        format!("cargo xtask run {rel} --check --log diag,unify,impls=trace"),
        format!("cargo xtask dump {rel} --item '*' --diff"),
    ];
    next.extend(finding_next(
        &rel,
        expect.unwrap_or(""),
        code.as_deref(),
        good.as_deref(),
    ));
    let next: Vec<String> = next.iter().map(|n| quote(n)).collect();
    let out = format!(
        "{id_line}\n{{\"schema\":\"cpl-why/1\",\"case\":{},\"file\":{},\"expect\":{},\"rows\":[{}],\"last_run\":{last_id},\"last_run_stale\":{},\"rerun\":{rerun},\"next\":[{}]}}\n",
        quote(id),
        quote(&rel),
        expect.map_or("null".to_string(), quote),
        rows.join(","),
        last_stale.is_some(),
        next.join(",")
    );
    Why::Found(out, failing)
}

/// The rerun's identity line, and the rerun as JSON: wall time, exit code, its diagnostics
/// and, for a case that expects output, whether the output matched.
/// For a rerun whose first diagnostic the expectation doesn't name: the reduce command that
/// keeps it, and, when the listed rows passed at commit `good`, the bisect that finds the break.
fn finding_next(rel: &str, expect: &str, code: Option<&str>, good: Option<&str>) -> Vec<String> {
    let Some(code) = code.filter(|c| !expect.contains(c)) else {
        return Vec::new();
    };
    let mut next = vec![format!("cargo xtask reduce {rel} --has {code}")];
    if let Some(good) = good {
        next.push(format!(
            "cargo xtask bisect {rel} --good {good} --has {code}"
        ));
    }
    next
}

/// The commit that last wrote `tests/status.tsv`, where its passing rows held.
fn listed_at(root: &Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["log", "-1", "--format=%h", "--", "tests/status.tsv"])
        .current_dir(root)
        .output()
        .ok()?;
    let sha = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !sha.is_empty()).then_some(sha)
}

fn rerun(bin: &Path, path: &Path, text: &str) -> (String, String, Option<String>) {
    let input = header_input(text);
    let check = run(
        bin,
        &[
            path.as_os_str(),
            "--check".as_ref(),
            "--json".as_ref(),
            "--log".as_ref(),
            "diag".as_ref(),
        ],
        &input,
    );
    let id = (check.stderr.lines())
        .find(|l| l.contains("\"cpl-id/1\""))
        .unwrap_or("{\"schema\":\"cpl-id/1\",\"build\":null}")
        .to_string();
    let diags: Vec<String> = (check.stdout.lines())
        .filter_map(|l| cpl_json::parse(l).ok())
        .map(|d| {
            let s = |k: &str| {
                d.get(k)
                    .and_then(|v| v.as_str())
                    .map_or("null".into(), quote)
            };
            let line = d.at(&["start", "line"]).as_i64().unwrap_or(0);
            format!(
                "{{\"code\":{},\"line\":{line},\"message\":{},\"origin\":{}}}",
                s("code"),
                s("message"),
                s("origin")
            )
        })
        .collect();
    let first_code = (check.stdout.lines())
        .filter_map(|l| cpl_json::parse(l).ok())
        .find_map(|d| d.get("code").and_then(|v| v.as_str()).map(str::to_string));
    let output = match parse_header(text) {
        Ok(Expect::OkOutput(want)) if check.code == Some(0) => {
            let ran = run(bin, &[path.as_os_str()], &input);
            let got = ran.stdout.trim_end().to_string();
            format!(
                ",\"output_ok\":{},\"output\":{}",
                got == want.trim_end(),
                quote(&got)
            )
        }
        _ => String::new(),
    };
    let code = check.code.map_or("null".into(), |c| c.to_string());
    let shown = diags.len().min(DIAGS);
    let rerun = format!(
        "{{\"ms\":{},\"exit\":{code},\"timed_out\":{},\"diags\":[{}],\"diags_dropped\":{}{output}}}",
        check.took.as_millis(),
        check.code.is_none(),
        diags[..shown].join(","),
        diags.len() - shown
    );
    (id, rerun, first_code)
}

struct Ran {
    stdout: String,
    stderr: String,
    code: Option<i32>,
    took: Duration,
}

fn run(bin: &Path, args: &[&std::ffi::OsStr], input: &[u8]) -> Ran {
    let start = Instant::now();
    let child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        let stderr = format!("cannot run {}", bin.display());
        return Ran {
            stdout: String::new(),
            stderr,
            code: None,
            took: start.elapsed(),
        };
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }
    while child.try_wait().ok().flatten().is_none() && start.elapsed() < WITHIN {
        std::thread::sleep(Duration::from_millis(5));
    }
    let timed_out = child.try_wait().ok().flatten().is_none();
    if timed_out {
        let _ = child.kill();
    }
    let out = child.wait_with_output().ok();
    let text = |b: Option<&Vec<u8>>| {
        b.map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    };
    Ran {
        stdout: text(out.as_ref().map(|o| &o.stdout)),
        stderr: text(out.as_ref().map(|o| &o.stderr)),
        code: if timed_out {
            None
        } else {
            out.and_then(|o| o.status.code())
        },
        took: start.elapsed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_case_no_id_holds_or_many_hold_names_what_to_pass() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let bin = Path::new("/nonexistent");
        let msg = |c| match why(&root, c, bin) {
            Why::Unknown(m) => m,
            Why::Found(..) => panic!("{c} matched one case"),
        };
        assert_eq!(
            msg("no-such-case-anywhere"),
            "no case id holds `no-such-case-anywhere`"
        );
        assert!(msg("core-01/").contains("cases match `core-01/`: core-01/"));
    }

    #[test]
    fn a_file_no_case_list_holds_is_shown_by_its_path() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = root.join("target/why-test");
        std::fs::create_dir_all(&dir).unwrap();
        crate::artifact::write(dir.join("found.cp"), "// expect: output 1\nprint(1)\n").unwrap();
        let Why::Found(out, _) = why(&root, "target/why-test/found.cp", Path::new("/nonexistent"))
        else {
            panic!("a file is a case")
        };
        assert!(
            out.contains(r#""case":"target/why-test/found.cp""#),
            "{out}"
        );
        assert!(out.contains(r#""rows":[]"#), "{out}");
        assert!(out.contains(r#""expect":"output 1""#), "{out}");
        crate::artifact::write(dir.join("bare.cp"), "fn main():\n    print(1)\n").unwrap();
        let Why::Found(out, _) = why(&root, "target/why-test/bare.cp", Path::new("/nonexistent"))
        else {
            panic!("a file is a case")
        };
        assert!(
            out.contains(r#""expect":null"#),
            "a first line is no expectation: {out}"
        );
    }

    #[test]
    fn a_diagnostic_the_expectation_does_not_name_points_at_reduce_and_bisect() {
        let next = finding_next("a.cp", "output 2", Some("E0606"), Some("abc123"));
        assert_eq!(
            next,
            [
                "cargo xtask reduce a.cp --has E0606",
                "cargo xtask bisect a.cp --good abc123 --has E0606"
            ]
        );
        assert_eq!(
            finding_next("a.cp", "error E0606", Some("E0606"), Some("x")),
            Vec::<String>::new()
        );
        assert_eq!(
            finding_next("a.cp", "output 2", None, Some("x")),
            Vec::<String>::new()
        );
        assert_eq!(finding_next("a.cp", "output 2", Some("E1"), None).len(), 1);
    }
}
