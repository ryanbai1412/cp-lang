//! Process tests of release 1 (cli.md 10.4): argv, exit codes, bytes, closed pipe, `cpl lsp`.
use std::io::{Read, Write};
use std::process::{Command, Stdio};

const CPL: &str = env!("CARGO_BIN_EXE_cpl");

fn frame(v: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{v}", v.len())
}

#[test]
fn exit_codes_and_stdout_bytes() {
    let out = Command::new(CPL).arg("--version").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.starts_with(b"cpl "));
    let out = Command::new(CPL)
        .args(["check", "--loud", "x.cp"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(CPL)
        .args(["check", "/nonexistent/x.cp"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn lsp_serves_diagnostics_over_stdio_and_exits() {
    let mut child = Command::new(CPL)
        .args(["lsp", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let uri = "file:///t/a.cp";
    let msgs = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#
            .to_string(),
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"cpl","version":1,"text":"print(y)\n"}}}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{uri}","version":2}},"contentChanges":[{{"text":"print(1)\n"}}]}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"cpl/run","params":{{"textDocument":{{"uri":"{uri}"}}}}}}"#
        ),
    ];
    let stdin = child.stdin.as_mut().unwrap();
    for m in &msgs {
        stdin.write_all(frame(m).as_bytes()).unwrap();
    }
    stdin.flush().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(3));
    for m in [
        r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#,
        r#"{"jsonrpc":"2.0","method":"exit"}"#,
    ] {
        stdin.write_all(frame(m).as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(0), "{out}");
    assert!(out.contains(r#""id":1"#), "{out}");
    assert!(out.contains("publishDiagnostics"), "{out}");
    assert!(out.contains(r#""stdout":"1\n""#), "{out}");
    let last = out.rsplit("Content-Length").next().unwrap();
    assert!(
        last.contains(r#""diagnostics":[]"#) || out.contains(r#""id":3"#),
        "{out}"
    );
}

#[test]
fn lsp_input_ending_before_exit_exits_1() {
    let mut child = Command::new(CPL)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    drop(child.stdin.take());
    assert_eq!(child.wait().unwrap().code(), Some(1));
}
