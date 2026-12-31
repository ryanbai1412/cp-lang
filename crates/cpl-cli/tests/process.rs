//! Process tests of release 1 (cli.md 10.4): argv, exit codes, bytes, closed pipe, `cpl lsp`.
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

const CPL: &str = env!("CARGO_BIN_EXE_cpl");

/// `cpl`, caching std under the test's target directory, never the user's.
fn cpl() -> Command {
    let mut c = Command::new(CPL);
    c.env(
        "XDG_CACHE_HOME",
        Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache"),
    );
    c
}

fn frame(v: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{v}", v.len())
}

#[test]
fn exit_codes_and_stdout_bytes() {
    let out = cpl().arg("--version").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.starts_with(b"cpl "));
    let out = cpl().args(["check", "--loud", "x.cp"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = cpl().args(["check", "/nonexistent/x.cp"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn lsp_serves_diagnostics_over_stdio_and_exits() {
    let mut child = cpl()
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
    let mut stdout = child.stdout.take().unwrap();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let reader = std::thread::spawn({
        let seen = seen.clone();
        move || {
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = stdout.read(&mut buf) {
                let mut seen = seen.lock().unwrap();
                seen.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        }
    });
    // Shut down once the run answered and diagnostics were published, however loaded the
    // machine is, not after a fixed wait.
    let answered = |s: &str| s.contains("publishDiagnostics") && s.contains(r#""id":2"#);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !answered(&seen.lock().unwrap()) && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let stdin = child.stdin.as_mut().unwrap();
    for m in [
        r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#,
        r#"{"jsonrpc":"2.0","method":"exit"}"#,
    ] {
        stdin.write_all(frame(m).as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    reader.join().unwrap();
    let out = seen.lock().unwrap().clone();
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
    let mut child = cpl()
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    drop(child.stdin.take());
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

/// Reads one framed message.
fn next_frame(out: &mut impl std::io::BufRead) -> String {
    let mut len = 0;
    loop {
        let mut line = String::new();
        assert!(out.read_line(&mut line).unwrap() > 0, "the server hung up");
        match line.trim_end() {
            "" => break,
            h => {
                if let Some(n) = h.strip_prefix("Content-Length: ") {
                    len = n.parse().unwrap();
                }
            }
        }
    }
    let mut body = vec![0; len];
    out.read_exact(&mut body).unwrap();
    String::from_utf8(body).unwrap()
}

#[cfg(target_os = "linux")]
fn resident_kb(pid: u32) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let line = status.lines().find(|l| l.starts_with("VmRSS:")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// One server opening, running and closing many programs stays about the size it was after the
/// first few: a closed document's answers go with it.
#[cfg(target_os = "linux")]
#[test]
fn lsp_memory_stays_bounded_across_closed_documents() {
    let mut child = cpl()
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut send = |m: &str| stdin.write_all(frame(m).as_bytes()).unwrap();
    send(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"capabilities":{}}}"#);
    send(r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#);
    let mut cycle = |i: usize| {
        let uri = format!("file:///t/p{i}.cp");
        let text = format!("fn f(x: Int) -> Int:\\n    return x + {i}\\n\\nprint(f(1))\\n");
        send(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"cpl","version":1,"text":"{text}"}}}}}}"#
        ));
        send(&format!(
            r#"{{"jsonrpc":"2.0","id":{},"method":"cpl/run","params":{{"textDocument":{{"uri":"{uri}"}}}}}}"#,
            i + 1
        ));
        let id = format!(r#""id":{}"#, i + 1);
        let reply = loop {
            let m = next_frame(&mut out);
            if m.contains(&id) {
                break m;
            }
        };
        assert!(
            reply.contains(&format!(r#""stdout":"{}\n""#, i + 1)),
            "{reply}"
        );
        send(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didClose","params":{{"textDocument":{{"uri":"{uri}"}}}}}}"#
        ));
    };
    for i in 0..10 {
        cycle(i);
    }
    let early = resident_kb(child.id());
    for i in 10..70 {
        cycle(i);
    }
    let late = resident_kb(child.id());
    drop(stdin);
    child.wait().unwrap();
    assert!(
        late < early + 32 * 1024,
        "{early} kB after 10 programs, {late} kB after 70"
    );
}

/// Many requests around edits, run on the server's threads: each gets exactly one reply, those
/// an edit superseded `ContentModified`, the cancelled one `RequestCancelled`.
#[test]
fn lsp_answers_every_request_once_across_edits() {
    let mut child = cpl()
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let uri = "file:///t/a.cp";
    let doc = format!(r#""textDocument":{{"uri":"{uri}"}}"#);
    let mut msgs = vec![
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#
            .to_string(),
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"cpl","version":1,"text":"let a = 1\nprint(a)\n"}}}}}}"#
        ),
    ];
    let ids = 10..40;
    for id in ids.clone() {
        let method = match id % 3 {
            0 => "textDocument/semanticTokens/full",
            1 => "textDocument/documentSymbol",
            _ => "textDocument/hover",
        };
        msgs.push(format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{{doc},"position":{{"line":1,"character":6}}}}}}"#
        ));
        if id % 5 == 0 {
            let version = id;
            msgs.push(format!(
                r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{uri}","version":{version}}},"contentChanges":[{{"range":{{"start":{{"line":0,"character":0}},"end":{{"line":0,"character":0}}}},"text":"\n"}}]}}}}"#
            ));
        }
    }
    msgs.push(r#"{"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":39}}"#.into());
    let mut stdin = child.stdin.take().unwrap();
    for m in &msgs {
        stdin.write_all(frame(m).as_bytes()).unwrap();
    }
    stdin.flush().unwrap();
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut replies: std::collections::BTreeMap<i64, Vec<String>> = Default::default();
    while ids.clone().any(|id| !replies.contains_key(&id)) {
        let body = read_frame(&mut stdout);
        let id = body.split(r#""id":"#).nth(1).and_then(|r| {
            let digits: String = r.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<i64>().ok()
        });
        if let Some(id) = id {
            replies.entry(id).or_default().push(body);
        }
    }
    for m in [
        r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#,
        r#"{"jsonrpc":"2.0","method":"exit"}"#,
    ] {
        stdin.write_all(frame(m).as_bytes()).unwrap();
    }
    drop(stdin);
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(0), "{rest}");
    for body in rest
        .split("Content-Length")
        .filter(|b| b.contains(r#""id":"#))
    {
        assert!(
            body.contains(r#""id":2,"#),
            "no second reply to a request: {body}"
        );
    }
    let all: Vec<&String> = replies.values().flatten().collect();
    assert!(ids.clone().all(|id| replies[&id].len() == 1), "{all:?}");
    assert!(replies[&39][0].contains("-32800"), "{all:?}");
    assert!(
        all.iter().any(|b| b.contains("-32801")),
        "an edit supersedes tokens: {all:?}"
    );
}

/// One `Content-Length` frame's body.
fn read_frame(input: &mut impl std::io::BufRead) -> String {
    let mut length = 0;
    loop {
        let mut line = String::new();
        assert!(
            input.read_line(&mut line).unwrap() > 0,
            "the server stopped early"
        );
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.strip_prefix("Content-Length:") {
            length = n.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body).unwrap();
    String::from_utf8(body).unwrap()
}

/// `lsp.t-hostile-frame`: a frame over the 64 MiB limit is answered with a parse error and
/// skipped unread, and the server keeps serving; a length past all memory allocates nothing.
#[test]
fn lsp_skips_an_oversized_frame_and_keeps_serving() {
    let mut child = cpl()
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let over = (64 << 20) + 1;
    let writer = std::thread::spawn(move || {
        write!(stdin, "Content-Length: {over}\r\n\r\n").unwrap();
        stdin.write_all(&vec![b' '; over]).unwrap();
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;
        stdin.write_all(frame(init).as_bytes()).unwrap();
        stdin
            .write_all(b"Content-Length: 99999999999\r\n\r\n")
            .unwrap();
    });
    let first = read_frame(&mut stdout);
    assert!(first.contains(r#""code":-32700"#), "{first}");
    let second = read_frame(&mut stdout);
    assert!(
        second.contains(r#""id":1"#) && second.contains("capabilities"),
        "{second}"
    );
    let third = read_frame(&mut stdout);
    assert!(third.contains(r#""code":-32700"#), "{third}");
    writer.join().unwrap();
    assert_eq!(
        child.wait().unwrap().code(),
        Some(1),
        "input ended before shutdown"
    );
}

/// A header with no length is answered with a parse error; no next frame can be found, so
/// input ends there.
#[test]
fn lsp_answers_a_header_without_a_length() {
    let mut child = cpl()
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"Content-Length: lots\r\n\r\n{}").unwrap();
    drop(stdin);
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let reply = read_frame(&mut stdout);
    assert!(reply.contains(r#""code":-32700"#), "{reply}");
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

/// `lsp.t-run`: drives one `cpl lsp` through a started run. A hover queued behind the run is
/// answered only once the run was taken, so what follows it reaches a running program.
fn started_run(
    source: &str,
) -> (
    std::process::Child,
    std::process::ChildStdin,
    std::io::BufReader<std::process::ChildStdout>,
) {
    let mut child = cpl()
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let text = cpl_json::escape_string(source);
    for m in [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#.to_string(),
        format!(r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"untitled:r","languageId":"cpl","version":1,"text":{text}}}}}}}"#),
        r#"{"jsonrpc":"2.0","id":5,"method":"cpl/run","params":{"textDocument":{"uri":"untitled:r"},"stdin":""}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":6,"method":"textDocument/hover","params":{"textDocument":{"uri":"untitled:r"},"position":{"line":0,"character":4}}}"#.to_string(),
    ] {
        stdin.write_all(frame(&m).as_bytes()).unwrap();
    }
    stdin.flush().unwrap();
    let mut stdout = stdout;
    while !read_frame(&mut stdout).contains(r#""id":6"#) {}
    (child, stdin, stdout)
}

/// The reply to the run (id 5), skipping everything else.
fn run_reply(stdout: &mut impl std::io::BufRead) -> String {
    loop {
        let f = read_frame(stdout);
        if f.contains(r#""id":5"#) {
            return f;
        }
    }
}

fn finish(mut child: std::process::Child, mut stdin: std::process::ChildStdin) {
    for m in [
        r#"{"jsonrpc":"2.0","id":99,"method":"shutdown"}"#,
        r#"{"jsonrpc":"2.0","method":"exit"}"#,
    ] {
        stdin.write_all(frame(m).as_bytes()).unwrap();
    }
    drop(stdin);
    assert_eq!(child.wait().unwrap().code(), Some(0));
}

#[test]
fn lsp_cancel_run_stops_the_run_it_names() {
    let (child, mut stdin, mut stdout) = started_run("var i = 0\nwhile true:\n    i += 1\n");
    let other = r#"{"jsonrpc":"2.0","method":"cpl/cancelRun","params":{"id":4}}"#;
    let cancel = r#"{"jsonrpc":"2.0","method":"cpl/cancelRun","params":{"id":5}}"#;
    stdin.write_all(frame(other).as_bytes()).unwrap();
    stdin.write_all(frame(cancel).as_bytes()).unwrap();
    stdin.flush().unwrap();
    let reply = run_reply(&mut stdout);
    assert!(reply.contains(r#""status":"cancelled""#), "{reply}");
    finish(child, stdin);
}

/// The run never ends on its own, so only its step limit or a cancel ends it. A hover sent after
/// the edit is answered once the edit applied; a run reply before it may only be the step limit
/// (on a machine so busy the run outlasts the edit), and after it only `cpl/cancelRun` stops
/// the run. Either way it ran the text it started from.
#[test]
fn lsp_an_edit_does_not_stop_a_started_run() {
    let source = "print(7)\nvar i = 0\nwhile true:\n    i += 1\n";
    let (child, mut stdin, mut stdout) = started_run(source);
    let edit = r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"untitled:r","version":2},"contentChanges":[{"text":"print(0)\n"}]}}"#;
    let hover = r#"{"jsonrpc":"2.0","id":8,"method":"textDocument/hover","params":{"textDocument":{"uri":"untitled:r"},"position":{"line":0,"character":1}}}"#;
    stdin.write_all(frame(edit).as_bytes()).unwrap();
    stdin.write_all(frame(hover).as_bytes()).unwrap();
    stdin.flush().unwrap();
    let reply = loop {
        let f = read_frame(&mut stdout);
        if f.contains(r#""id":5"#) {
            assert!(
                f.contains(r#""status":"limit""#),
                "the edit stopped the run: {f}"
            );
            break f;
        }
        if f.contains(r#""id":8"#) {
            let cancel = r#"{"jsonrpc":"2.0","method":"cpl/cancelRun","params":{"id":5}}"#;
            stdin.write_all(frame(cancel).as_bytes()).unwrap();
            stdin.flush().unwrap();
            let reply = run_reply(&mut stdout);
            assert!(reply.contains(r#""status":"cancelled""#), "{reply}");
            break reply;
        }
    };
    assert!(
        reply.contains(r#""stdout":"7\n""#),
        "the text it started from: {reply}"
    );
    finish(child, stdin);
}

#[test]
fn check_caches_std_and_loads_it_the_next_time() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("std-cache");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("a.cp");
    std::fs::write(&file, "let x: int = \"a\"\nprint(1)\n").unwrap();
    let check = || {
        let out = Command::new(CPL)
            .env("XDG_CACHE_HOME", &root)
            .arg("check")
            .arg(&file)
            .output()
            .unwrap();
        (out.status.code(), out.stdout, out.stderr)
    };
    let first = check();
    assert_eq!(first.0, Some(1), "{first:?}");
    let stds: Vec<_> = (std::fs::read_dir(root.join("cpl")).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bin"))
        .collect();
    assert_eq!(stds.len(), 1, "{stds:?}");
    let std = &stds[0];
    let (written, bytes) = (
        std::fs::metadata(std).unwrap().modified().unwrap(),
        std::fs::read(std).unwrap(),
    );
    assert_eq!(check(), first);
    assert_eq!(
        std::fs::metadata(std).unwrap().modified().unwrap(),
        written,
        "loaded, not rewritten"
    );
    std::fs::write(std, b"CPLA damaged").unwrap();
    assert_eq!(check(), first);
    assert_eq!(
        std::fs::read(std).unwrap(),
        bytes,
        "a damaged cache is written again"
    );
}
