//! Library tests of release 1 (cli.md 10.4): each names the spec row it covers.
use crate::{read, report, Args, Command, Exit, Invocation, Report};
use cpl_json::Value;
use std::path::{Path, PathBuf};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cpl-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn args(argv: &[&str]) -> Args {
    let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    match Args::parse(&argv) {
        Ok(Invocation::Report(a)) => a,
        other => panic!("{argv:?} parsed as {other:?}"),
    }
}

fn cpl(argv: &[&str], stdin: &str) -> Report {
    let mut a = args(argv);
    let ws = read(&mut a, &mut stdin.as_bytes());
    report(&a, &ws.snapshot())
}

fn keys(v: &Value) -> Vec<&str> {
    match v {
        Value::Object(m) => m.keys().map(String::as_str).collect(),
        _ => panic!("not an object: {v:?}"),
    }
}

fn file(d: &Path, name: &str, text: &[u8]) -> String {
    let p = d.join(name);
    std::fs::write(&p, text).unwrap();
    p.display().to_string()
}

#[test]
fn usage_errors_name_the_command_rcli_1() {
    let parse =
        |argv: &[&str]| Args::parse(&argv.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let e = parse(&["check", "--loud", "a.cp"]).unwrap_err();
    assert_eq!(e.to_string(), "cpl: `check` has no option `--loud`; `cpl check --help` lists them\nusage: cpl check [--json] FILE...\n");
    assert!(parse(&[]).is_err());
    assert!(parse(&["frobnicate"]).is_err());
    assert!(parse(&["run"]).is_err());
    assert!(parse(&["run", "a", "b", "c"]).is_err());
    assert!(parse(&["check"]).is_err());
    assert!(parse(&["run", "--steps", "x", "a.cp"]).is_err());
    assert!(matches!(parse(&["lsp", "--stdio"]), Ok(Invocation::Lsp)));
    assert!(args(&["check", "--format", "json", "a.cp"]).json);
    assert_eq!(args(&["run", "--help"]).command, Command::Help);
}

#[test]
fn help_lists_every_command_with_the_spec_keys_rcli_2() {
    let r = cpl(&["--help", "--json"], "");
    assert_eq!(keys(r.json()), ["commands", "version"]);
    let Value::Array(cs) = r.json().get("commands").unwrap() else {
        panic!()
    };
    let names: Vec<_> = cs
        .iter()
        .map(|c| c.get("name").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(names, ["check", "run", "fmt", "lsp"]);
    for c in cs {
        assert_eq!(keys(c), ["help", "json", "name", "summary", "usage"]);
        let name = c.get("name").unwrap().as_str().unwrap();
        let _ = args(&[name, "--help"]);
    }
}

#[test]
fn check_reports_errors_and_unreadable_files_rcli_2() {
    let d = dir("check");
    let ok = file(&d, "ok.cp", b"print(1)\n");
    let bad = file(&d, "bad.cp", b"print(\"x)\n");
    let utf = file(&d, "utf.cp", b"\xff\xfe");
    let empty = file(&d, "empty.cp", b"");
    let missing = d.join("none.cp").display().to_string();
    let folder = d.display().to_string();
    assert_eq!(cpl(&["check", &ok, &empty], "").exit(), Exit::Ok);
    let r = cpl(&["check", "--json", &ok, &bad, &utf, &missing, &folder], "");
    assert_eq!(r.exit(), Exit::Errors);
    assert_eq!(keys(r.json()), ["files", "view"]);
    let Value::Array(files) = r.json().get("files").unwrap() else {
        panic!()
    };
    let oks: Vec<_> = files.iter().map(|f| f.get("ok").unwrap().clone()).collect();
    assert_eq!(
        oks,
        [
            true.into(),
            false.into(),
            false.into(),
            false.into(),
            false.into()
        ]
    );
    assert_eq!(keys(&files[1]), ["diagnostics", "error", "ok", "path"]);
    assert_eq!(
        files[2].get("error").unwrap().as_str(),
        Some("not UTF-8 text (byte 0)")
    );
    assert_eq!(
        files[4].get("error").unwrap().as_str(),
        Some("is a folder, not a file")
    );
    let text = String::from_utf8_lossy(r.stderr()).into_owned();
    assert!(text.contains("error[E0003]"), "{text}");
}

#[test]
fn run_exit_codes_follow_the_outcome_table() {
    let d = dir("run");
    let echo = file(&d, "echo.cp", b"print(read_line())\n");
    let input = file(&d, "in.txt", b"hello\n");
    let r = cpl(&["run", &echo, &input], "");
    assert_eq!((r.exit(), r.text()), (Exit::Ok, &b"hello\n"[..]));
    assert_eq!(cpl(&["run", &echo], "from stdin\n").text(), b"from stdin\n");
    let trap = file(&d, "trap.cp", b"let xs = [1, 2]\nprint(xs[5])\n");
    let r = cpl(&["run", "--json", &trap], "");
    assert_eq!(r.exit(), Exit::ProgramFailed);
    assert_eq!(
        keys(r.json()),
        [
            "error",
            "stderr",
            "stdout",
            "step_count",
            "time_ms",
            "truncated",
            "view"
        ]
    );
    let stderr = String::from_utf8_lossy(r.stderr()).into_owned();
    assert!(stderr.lines().any(|l| l.starts_with("error[R")), "{stderr}");
    let spin = file(&d, "spin.cp", b"var i = 0\nwhile true:\n    i += 1\n");
    assert_eq!(
        cpl(&["run", "--steps", "1000", &spin], "").exit(),
        Exit::ProgramFailed
    );
    let bad = file(&d, "bad.cp", b"print(\n");
    assert_eq!(cpl(&["run", &bad], "").exit(), Exit::Errors);
    let missing = d.join("none.txt").display().to_string();
    assert_eq!(cpl(&["run", &echo, &missing], "").exit(), Exit::Errors);
}

#[test]
fn fmt_checks_writes_and_leaves_broken_files_alone() {
    let d = dir("fmt");
    let messy = file(&d, "messy.cp", b"let  x =1\nprint( x )\n");
    let bad = file(&d, "bad.cp", b"print(\"x)\n");
    let r = cpl(&["fmt", "--check", &messy], "");
    assert_eq!((r.exit(), r.writes().len()), (Exit::Errors, 0));
    let r = cpl(&["fmt", &d.display().to_string()], "");
    assert_eq!(r.exit(), Exit::Errors, "bad.cp does not lex");
    assert_eq!(r.writes().len(), 1);
    assert_eq!(r.writes()[0].0, messy);
    assert!(!r.writes().iter().any(|(p, _)| *p == bad));
    let r = cpl(&["fmt", "-"], "let  y =2\n");
    assert_eq!((r.exit(), r.text()), (Exit::Ok, &b"let y = 2\n"[..]));
}

#[test]
fn reports_are_deterministic() {
    let d = dir("det");
    let bad = file(&d, "bad.cp", b"let x: Int = \"s\"\nprint(y)\n");
    let a = cpl(&["check", "--json", &bad], "");
    let b = cpl(&["check", "--json", &bad], "");
    assert_eq!(cpl_json::to_string(a.json()), cpl_json::to_string(b.json()));
}
