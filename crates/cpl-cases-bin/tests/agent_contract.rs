//! Every `cpl-dev` tool an agent reads (`dump`, `query`, `perf`, `code`) keeps the machine
//! contract (signals.md 1a, check signals.agent): by default each line is a JSON record with a
//! `schema`, the first the run's `cpl-id/1` identity and the last its `cpl-end/1` count, a
//! rejected program included; `--text` keeps the identity and end lines, labelled.

use std::path::PathBuf;
use std::process::Command;

fn file(name: &str, source: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cpl-agent-contract-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, source).unwrap();
    path
}

fn lines(args: &[&str]) -> (Option<i32>, Vec<String>) {
    let out = Command::new(env!("CARGO_BIN_EXE_cpl-dev"))
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    (out.status.code(), text.lines().map(String::from).collect())
}

fn kept(args: &[&str], code: i32) {
    let (got, lines) = lines(args);
    assert_eq!(got, Some(code), "{args:?}: {lines:?}");
    let (first, last) = (&lines[0], &lines[lines.len() - 1]);
    assert!(
        first.starts_with(r#"{"schema":"cpl-id/1","build":""#),
        "{args:?}: {first}"
    );
    assert!(first.contains(r#""input":""#), "{args:?}: {first}");
    assert!(
        last.starts_with(r#"{"schema":"cpl-end/1","records":"#),
        "{args:?}: {last}"
    );
    for l in &lines {
        let record = l.starts_with('{') && l.ends_with('}') && l.contains(r#""schema":"cpl-"#);
        assert!(record, "{args:?}: no record: {l}");
        let debug = l.contains("Some(") || l.contains("{ ") || l.contains(r#""debug":"#);
        assert!(!debug, "{args:?}: Debug text: {l}");
    }
}

#[test]
fn every_tool_prints_identity_first_records_then_its_end() {
    let ok = file(
        "ok.cp",
        "fn twice(n: Int) -> Int = n * 2\nprint(twice(3))\n",
    );
    let ok = ok.to_str().unwrap();
    kept(&["dump", ok, "--item", "twice"], 0);
    kept(&["dump", ok, "--item", "twice", "--after-all", "--diff"], 0);
    kept(&["query", ok, "body@program.twice", "--deps"], 0);
    kept(&["perf", ok], 0);
    kept(&["code", ok], 0);
    let rejected = file("rejected.cp", "let x: Int = \"a\"\nprint(x)\n");
    kept(&["dump", rejected.to_str().unwrap()], 1);
}

#[test]
fn perf_reports_build_phases_even_when_rows_are_truncated() {
    let source = file("phases.cp", "print(1)\n");
    let (code, rows) = lines(&[
        "perf",
        source.to_str().unwrap(),
        "--by",
        "stage",
        "--limit",
        "1",
    ]);
    assert_eq!(code, Some(0), "{rows:?}");
    let end = cpl_json::parse(rows.last().unwrap()).unwrap();
    let time = |key| end.get(key).unwrap().as_u64().unwrap();
    assert!(time("build_us") + time("emit_us") <= time("wall_us"));
    assert!(time("decls_self_us") <= time("setup_us") + time("apply_us") + time("build_us"));
    assert!(time("decls_self_us") > 0);
}

#[test]
fn text_output_keeps_the_identity_and_end_lines() {
    let ok = file("text.cp", "print(1)\n");
    let (code, lines) = lines(&["code", ok.to_str().unwrap(), "--text"]);
    assert_eq!(code, Some(0), "{lines:?}");
    assert!(
        lines[0].starts_with(r#"[id] {"schema":"cpl-id/1""#),
        "{lines:?}"
    );
    assert!(lines[lines.len() - 1].starts_with("[end] "), "{lines:?}");
}
