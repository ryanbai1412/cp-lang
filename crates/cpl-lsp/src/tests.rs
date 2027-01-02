//! Protocol sessions against the server core: lifecycle, document sync and pushed diagnostics.
use super::Server;
use cpl_json::{parse, Value};

fn msg(s: &str) -> Value {
    parse(s).unwrap()
}

fn drain(s: &mut Server) -> Vec<Value> {
    let mut out = Vec::new();
    while !s.idle() {
        out.extend(s.tick());
    }
    out
}

fn started() -> Server {
    // A shared-process test run can reuse std. Keep nextest's isolated
    // sessions on the same cold start as a new browser worker.
    let mut s = if std::env::var_os("NEXTEST").is_some() {
        Server::default()
    } else {
        Server {
            std_root: Some("file:///".into()),
            ..Server::new(cpl_api::Workspace::closed_warm())
        }
    };
    s.handle(&msg(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
    ));
    s.handle(&msg(
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    ));
    s
}

fn open(s: &mut Server, text: &str) {
    let text = cpl_json::escape_string(text);
    let m = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"untitled:a","languageId":"cpl","version":1,"text":{text}}}}}}}"#
    );
    assert!(s.handle(&msg(&m)).is_empty());
}

fn change(s: &mut Server, version: i32, range: &str, text: &str) -> Vec<Value> {
    let m = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"untitled:a","version":{version}}},"contentChanges":[{{"range":{range},"text":"{text}"}}]}}}}"#
    );
    s.handle(&msg(&m))
}

fn published(out: &[Value]) -> Vec<&Value> {
    (out.iter())
        .filter(|m| m.at(&["method"]).as_str() == Some("textDocument/publishDiagnostics"))
        .map(|m| m.at(&["params"]))
        .collect()
}

#[test]
fn a_request_before_initialize_is_refused() {
    let mut s = Server::default();
    let out = s.handle(&msg(
        r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/hover","params":{}}"#,
    ));
    assert_eq!(out[0].at(&["error", "code"]).as_i64(), Some(-32002));
}

#[test]
fn utf8_is_chosen_only_when_offered() {
    let mut s = Server::default();
    let out = s.handle(&msg(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{"general":{"positionEncodings":["utf-16","utf-8"]}}}}"#,
    ));
    let caps = out[0].at(&["result", "capabilities"]);
    assert_eq!(caps.at(&["positionEncoding"]).as_str(), Some("utf-8"));
    let out = started().handle(&msg(r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#));
    assert!(out[0].at(&["result"]).is_null());
}

#[test]
fn a_type_error_is_published_at_its_range_with_its_version() {
    let mut s = started();
    open(&mut s, "// 𝄞𝄞\nlet x: Int = \"a\"\nprint(x)\n");
    let out = drain(&mut s);
    let p = published(&out);
    assert_eq!(p.len(), 1, "{out:?}");
    assert_eq!(p[0].at(&["version"]).as_i64(), Some(1));
    let ds = p[0].at(&["diagnostics"]).as_array().unwrap();
    assert_eq!(ds.len(), 1, "{ds:?}");
    let d = &ds[0];
    assert_eq!(d.at(&["range", "start", "line"]).as_u32(), Some(1));
    assert_eq!(d.at(&["range", "start", "character"]).as_u32(), Some(13));
    assert_eq!(d.at(&["source"]).as_str(), Some("cpl"));
}

/// An arm that never runs is published greyed, with its code's page and its place in the list.
#[test]
fn an_unreachable_arm_is_published_unnecessary_with_its_page() {
    let mut s = started();
    open(
        &mut s,
        "let x = match cmp(2, 1):\n    less => \"l\"\n    Greater => \"g\"\nprint(x)\n",
    );
    let out = drain(&mut s);
    let ds = published(&out)[0].at(&["diagnostics"]).as_array().unwrap();
    let d = (ds
        .iter()
        .find(|d| d.at(&["code"]).as_str() == Some("E0318")))
    .expect("E0318");
    assert_eq!(
        d.at(&["tags"]).as_array().unwrap()[0].as_i64(),
        Some(1),
        "{d:?}"
    );
    let page = Some("https://cp-lang.org/errors/E0318");
    assert_eq!(d.at(&["codeDescription", "href"]).as_str(), page);
    let at = ds.iter().position(|e| e == d).unwrap() as i64;
    assert_eq!(d.at(&["data"]).as_i64(), Some(at));
}

#[test]
fn fixing_the_error_publishes_an_empty_list_at_the_new_version() {
    let mut s = started();
    open(&mut s, "let x: Int = \"a\"\nprint(x)\n");
    drain(&mut s);
    let r = r#"{"start":{"line":0,"character":13},"end":{"line":0,"character":16}}"#;
    change(&mut s, 2, r, "1");
    let out = drain(&mut s);
    let p = published(&out);
    assert_eq!(p.len(), 1, "{out:?}");
    assert_eq!(p[0].at(&["version"]).as_i64(), Some(2));
    assert_eq!(
        p[0].at(&["diagnostics"]).as_array().map(<[Value]>::len),
        Some(0)
    );
}

#[test]
fn edits_queued_together_apply_as_one_revision_and_publish_once() {
    let mut s = started();
    open(&mut s, "print(1)\n");
    let r = r#"{"start":{"line":0,"character":6},"end":{"line":0,"character":7}}"#;
    change(&mut s, 2, r, "\\\"a\\\"");
    change(
        &mut s,
        3,
        r#"{"start":{"line":0,"character":9},"end":{"line":0,"character":9}}"#,
        " + 1",
    );
    let out = drain(&mut s);
    let p = published(&out);
    assert_eq!(p.len(), 1, "{out:?}");
    assert_eq!(p[0].at(&["version"]).as_i64(), Some(3));
    assert_eq!(
        p[0].at(&["diagnostics"]).as_array().map(<[Value]>::len),
        Some(1)
    );
}

#[test]
fn a_change_outside_the_document_drops_it_and_says_so() {
    let mut s = started();
    open(&mut s, "print(1)\n");
    drain(&mut s);
    let r = r#"{"start":{"line":9,"character":0},"end":{"line":9,"character":1}}"#;
    let m = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"untitled:a","version":2}},"contentChanges":[{{"range":{r},"text":"x"}}]}}}}"#
    );
    let out = s.handle(&msg(&m));
    assert_eq!(published(&out).len(), 1);
    assert!(out
        .iter()
        .any(|m| m.at(&["method"]).as_str() == Some("window/logMessage")));
}

#[test]
fn exit_after_shutdown_is_zero_and_otherwise_one() {
    let mut s = started();
    s.handle(&msg(r#"{"jsonrpc":"2.0","method":"exit"}"#));
    assert_eq!(s.exit_code(), Some(1));
    let mut s = started();
    s.handle(&msg(r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#));
    s.handle(&msg(r#"{"jsonrpc":"2.0","method":"exit"}"#));
    assert_eq!(s.exit_code(), Some(0));
}

/// A started server that runs programs, as the native host and the run worker are.
fn runner() -> Server {
    let mut s = started();
    s.allow_runs();
    s
}

fn run(s: &mut Server, stdin: &str, limits: &str) -> Value {
    let stdin = cpl_json::escape_string(stdin);
    let m = format!(
        r#"{{"jsonrpc":"2.0","id":9,"method":"cpl/run","params":{{"textDocument":{{"uri":"untitled:a"}},"stdin":{stdin}{limits}}}}}"#
    );
    assert!(s.handle(&msg(&m)).is_empty(), "a run is answered by a tick");
    let out = drain(s);
    let reply = out.iter().find(|m| m.at(&["id"]).as_i64() == Some(9));
    reply.expect("the run's reply").clone()
}

#[test]
fn multitest_spans_follow_case_calls_not_lines() {
    let mut s = runner();
    open(
        &mut s,
        "@!multitest\nlet n: Int = read()\nif n > 0:\n    print(n)\n    print(n)\n",
    );
    let stdin = "3\n2 0\n5\n";
    let r = run(&mut s, stdin, r#","caseSpans":true"#);
    let spans = r.at(&["result", "caseSpans"]).as_array().unwrap();
    assert_eq!(r.at(&["result", "countedCases"]), &Value::Bool(true));
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[0].at(&["output"]), &msg("[0,4]"));
    assert_eq!(spans[1].at(&["output"]), &msg("[4,4]"));
    assert_eq!(spans[2].at(&["input"]), &msg("[6,8]"));
    assert_eq!(spans[2].at(&["complete"]), &Value::Bool(true));
    assert!(run(&mut s, stdin, "")
        .at(&["result"])
        .get("caseSpans")
        .is_none());
}

#[test]
fn multitest_debug_order_is_independent_of_answer_spans() {
    let mut s = runner();
    open(
        &mut s,
        "@!multitest\nlet n: Int = read()\nprint(n)\ndebug(n, label: \"x\")\nprint(n)\n",
    );
    let r = run(&mut s, "2\n1\n2\n", r#","caseSpans":true"#);
    assert_eq!(r.at(&["result", "stdout"]), &msg(r#""1\n1\n2\n2\n""#));
    assert_eq!(r.at(&["result", "debugWrites"]), &msg("[[2,6,0],[6,12,1]]"));
}

#[test]
fn multitest_debug_separates_setup_and_silent_cases() {
    let mut s = runner();
    open(
        &mut s,
        "debug(0, label: \"x\")\n@!multitest\nlet n: Int = read()\ndebug(n, label: \"x\")\n",
    );
    let r = run(&mut s, "2\n1\n2\n", r#","caseSpans":true"#);
    assert_eq!(
        r.at(&["result", "debugWrites"]),
        &msg("[[0,6],[0,12,0],[0,18,1]]")
    );
}

#[test]
fn multitest_spans_survive_tiny_case_bodies() {
    let mut s = runner();
    open(&mut s, "@!multitest\nlet n: Int = read()\nprint(n)\n");
    let r = run(&mut s, "2\n1\n2\n", r#","caseSpans":true"#);
    let spans = r.at(&["result", "caseSpans"]).as_array().unwrap();
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[1].at(&["output"]), &msg("[2,4]"));
}

#[test]
fn multitest_spans_handle_unicode_eof_traps_and_truncation() {
    let mut s = runner();
    open(
        &mut s,
        "@!multitest(until_eof)\nlet n: Int = read()\nif n == 0:\n    return\nprint(\"ok\")\n",
    );
    let input = "0\n\n2\né\n";
    let r = run(&mut s, input, r#","caseSpans":true"#);
    assert_eq!(r.at(&["result", "countedCases"]), &Value::Bool(false));
    let spans = r.at(&["result", "caseSpans"]).as_array().unwrap();
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[0].at(&["complete"]), &Value::Bool(true));
    assert_eq!(spans[1].at(&["input"]), &msg("[2,5]"));
    assert_eq!(spans[1].at(&["output"]), &msg("[0,3]"));
    assert_eq!(spans[2].at(&["complete"]), &Value::Bool(false));
    assert_eq!(spans[2].at(&["input"]), &msg("[5,8]"));
    let cut = run(
        &mut s,
        input,
        r#","caseSpans":true,"limits":{"outputBytes":1}"#,
    );
    assert!(cut.at(&["result"]).get("caseSpans").is_none());
}

#[test]
fn a_run_reads_stdin_and_prints() {
    let mut s = runner();
    open(&mut s, "let n: Int = read()\nprint(n * 2)\n");
    let r = run(&mut s, "21\n", "");
    let r = r.at(&["result"]);
    assert_eq!(r.at(&["kind"]).as_str(), Some("ran"), "{r:?}");
    assert_eq!(r.at(&["status"]).as_str(), Some("exit"));
    assert_eq!(r.at(&["stdout"]).as_str(), Some("42\n"));
    assert_eq!(r.at(&["exitCode"]).as_i64(), Some(0));
    assert!(r.get("recording").is_none());
}

#[test]
fn recording_keeps_call_instances_and_one_global_history() {
    let mut s = runner();
    open(
        &mut s,
        "var total = 0\nfn add(x: Int) -> Int = x + 1\nfn bump(k: Int):\n    \
total = total + add(k)\nlet n: Int = read()\nfor i in 0..n:\n    bump(i)\nprint(total)\n",
    );
    let reply = run(&mut s, "2", r#","record":true"#);
    let r = reply.at(&["result"]);
    assert_eq!(r.at(&["stdout"]).as_str(), Some("3\n"), "{r}");
    assert_eq!(r.at(&["recording", "truncated"]), &Value::Bool(false));
    let events = r.at(&["recording", "events"]).as_array().unwrap();
    let writes: Vec<_> = events
        .iter()
        .filter(|e| e.at(&["name"]).as_str() == Some("total"))
        .collect();
    assert_eq!(writes.len(), 3);
    let global = writes[0].at(&["binding"]).as_str().unwrap();
    for (e, (frame, value, line)) in writes.iter().zip([(0, "0", 0), (1, "1", 3), (3, "3", 3)]) {
        assert_eq!(e.at(&["kind"]).as_str(), Some("write"));
        assert_eq!(e.at(&["binding"]).as_str(), Some(global));
        assert_eq!(e.at(&["frame"]).as_i64(), Some(frame));
        assert_eq!(e.at(&["values"]), &Value::Array(vec![value.into()]));
        assert_eq!(e.at(&["range", "start", "line"]).as_i64(), Some(line));
    }
    let add: Vec<_> = events
        .iter()
        .filter(|e| e.at(&["func"]).as_str() == Some("add"))
        .collect();
    assert_eq!(add.len(), 6);
    for (call, (frame, arg, result)) in add
        .as_chunks::<3>()
        .0
        .iter()
        .zip([(2, "0", "1"), (4, "1", "2")])
    {
        for (e, (kind, name, value)) in call.iter().zip([
            ("enter", "add", arg),
            ("bind", "x", arg),
            ("exit", "add", result),
        ]) {
            assert_eq!(e.at(&["kind"]).as_str(), Some(kind));
            assert_eq!(e.at(&["name"]).as_str(), Some(name));
            assert_eq!(e.at(&["frame"]).as_i64(), Some(frame));
            assert_eq!(e.at(&["depth"]).as_i64(), Some(2));
            assert_eq!(e.at(&["values"]), &Value::Array(vec![value.into()]));
            assert_eq!(e.at(&["range", "start", "line"]).as_i64(), Some(1));
        }
    }
    let ordinary = run(&mut s, "2", r#","record":false"#);
    assert!(ordinary.at(&["result"]).get("recording").is_none());
}

#[test]
fn recording_stops_before_a_trapping_write() {
    let mut s = runner();
    open(&mut s, "var n = 7\nlet a = [1, 2]\nn = a[5]\n");
    let reply = run(&mut s, "", r#","record":true"#);
    let r = reply.at(&["result"]);
    assert_eq!(r.at(&["status"]).as_str(), Some("trap"), "{r}");
    assert_eq!(
        r.at(&["trap", "location", "range", "start", "line"])
            .as_i64(),
        Some(2)
    );
    let events = r.at(&["recording", "events"]).as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].at(&["values"]), &msg(r#"["7"]"#));
    assert_eq!(events[1].at(&["name"]).as_str(), Some("a"));
    assert!(r.at(&["stderr"]).as_str().unwrap().contains("n = 7"));
}

#[test]
fn a_program_that_does_not_build_answers_its_diagnostics() {
    let mut s = runner();
    open(&mut s, "let x: Int = \"a\"\nprint(x)\n");
    let r = run(&mut s, "", "");
    let r = r.at(&["result"]);
    assert_eq!(r.at(&["kind"]).as_str(), Some("diagnostics"));
    let codes: Vec<_> = (r.at(&["diagnostics"]).as_array().unwrap().iter())
        .map(|d| d.at(&["code"]).as_str().unwrap().to_string())
        .collect();
    assert_eq!(codes, ["E0302"]);
}

#[test]
fn a_trap_names_its_code_and_the_site_it_failed_at() {
    let mut s = runner();
    open(&mut s, "let a = [1, 2]\nprint(a[5])\n");
    let r = run(&mut s, "", "");
    let r = r.at(&["result"]);
    assert_eq!(r.at(&["status"]).as_str(), Some("trap"), "{r:?}");
    assert!(r.at(&["trap", "code"]).as_str().is_some());
    assert_eq!(
        r.at(&["trap", "location", "uri"]).as_str(),
        Some("untitled:a")
    );
    assert_eq!(
        r.at(&["trap", "location", "range", "start", "line"])
            .as_i64(),
        Some(1)
    );
    assert!(r.at(&["stderr"]).as_str().unwrap().starts_with("trap: "));
}

#[test]
fn an_endless_loop_ends_at_the_step_limit() {
    let mut s = runner();
    open(&mut s, "var i = 0\nwhile true:\n    i += 1\n");
    let r = run(&mut s, "", r#","limits":{"steps":1000}"#);
    let r = r.at(&["result"]);
    assert_eq!(r.at(&["status"]).as_str(), Some("limit"), "{r:?}");
    assert_eq!(r.at(&["limit"]).as_str(), Some("steps"));
    let recorded = run(&mut s, "", r#","record":true,"limits":{"steps":1000}"#);
    let r = recorded.at(&["result"]);
    assert_eq!(r.at(&["limit"]).as_str(), Some("steps"));
    assert_eq!(r.at(&["stdout"]).as_str(), Some(""));
    assert_eq!(r.at(&["recording", "truncated"]), &Value::Bool(false));
    let events = r.at(&["recording", "events"]).as_array().unwrap();
    assert!(!events.is_empty());
    for (i, e) in events.iter().enumerate() {
        assert_eq!(e.at(&["values"]), &Value::Array(vec![i.to_string().into()]));
    }
}

#[test]
fn output_past_the_limit_is_cut() {
    let mut s = runner();
    open(&mut s, "for i in 0..1000:\n    print(i)\n");
    let r = run(&mut s, "", r#","limits":{"outputBytes":10}"#);
    let r = r.at(&["result"]);
    assert_eq!(r.at(&["stdout"]).as_str(), Some("0\n1\n2\n3\n4\n"), "{r:?}");
    assert_eq!(r.at(&["truncated"]), &Value::Bool(true));
    assert_eq!(r.at(&["status"]).as_str(), Some("exit"));
}

#[test]
fn an_edit_before_the_run_starts_makes_it_content_modified() {
    let mut s = runner();
    open(&mut s, "print(1)\n");
    drain(&mut s);
    let m = r#"{"jsonrpc":"2.0","id":9,"method":"cpl/run","params":{"textDocument":{"uri":"untitled:a"},"stdin":""}}"#;
    assert!(s.handle(&msg(m)).is_empty());
    let range = r#"{"start":{"line":0,"character":6},"end":{"line":0,"character":7}}"#;
    let mut out = change(&mut s, 2, range, "2");
    out.extend(drain(&mut s));
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(9))
        .unwrap();
    assert_eq!(reply.at(&["error", "code"]).as_i64(), Some(-32801));
}

#[test]
fn a_build_answers_the_cpp_and_its_size() {
    let mut s = runner();
    open(&mut s, "let n: Int = read()\nprint(n * 2)\n");
    drain(&mut s);
    let m = r#"{"jsonrpc":"2.0","id":9,"method":"cpl/build","params":{"textDocument":{"uri":"untitled:a"}}}"#;
    assert!(
        s.handle(&msg(m)).is_empty(),
        "a build is answered by a tick"
    );
    let out = drain(&mut s);
    let r = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(9))
        .unwrap();
    assert_eq!(r.at(&["result", "kind"]).as_str(), Some("built"));
    let cpp = r.at(&["result", "cpp"]).as_str().unwrap();
    assert!(cpp.contains("main("));
    assert_eq!(r.at(&["result", "bytes"]).as_i64(), Some(cpp.len() as i64));
    assert_eq!(r.at(&["result", "limit"]).as_i64(), Some(32 * 1024));
    let fit = match cpp.len() {
        n if n > 32 * 1024 => "over",
        n if n > 16 * 1024 => "warn",
        _ => "fits",
    };
    assert_eq!(r.at(&["result", "fit"]).as_str(), Some(fit));
    assert_eq!(r.at(&["result", "judge", "name"]).as_str(), Some("generic"));
    assert!(r.at(&["result", "judge", "title"]).as_str().is_some());
}

#[test]
fn a_build_for_a_judge_cpl_does_not_know_is_refused() {
    let mut s = runner();
    open(&mut s, "// judge: nowhere\nprint(1)\n");
    drain(&mut s);
    let m = r#"{"jsonrpc":"2.0","id":9,"method":"cpl/build","params":{"textDocument":{"uri":"untitled:a"}}}"#;
    s.handle(&msg(m));
    let out = drain(&mut s);
    let r = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(9))
        .unwrap();
    assert_eq!(r.at(&["error", "code"]).as_i64(), Some(-32602));
}

#[test]
fn a_build_that_does_not_check_answers_diagnostics() {
    let mut s = runner();
    open(&mut s, "print(x)\n");
    drain(&mut s);
    let m = r#"{"jsonrpc":"2.0","id":9,"method":"cpl/build","params":{"textDocument":{"uri":"untitled:a"}}}"#;
    s.handle(&msg(m));
    let out = drain(&mut s);
    let r = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(9))
        .unwrap();
    assert_eq!(r.at(&["result", "kind"]).as_str(), Some("diagnostics"));
}

#[test]
fn a_language_server_refuses_a_build() {
    let mut s = started();
    open(&mut s, "print(1)\n");
    let m = r#"{"jsonrpc":"2.0","id":9,"method":"cpl/build","params":{"textDocument":{"uri":"untitled:a"}}}"#;
    let out = s.handle(&msg(m));
    assert_eq!(out[0].at(&["error", "code"]).as_i64(), Some(-32601));
}

#[test]
fn a_run_of_a_document_not_open_is_refused() {
    let mut s = runner();
    let m = r#"{"jsonrpc":"2.0","id":9,"method":"cpl/run","params":{"textDocument":{"uri":"untitled:z"}}}"#;
    let out = s.handle(&msg(m));
    assert_eq!(out[0].at(&["error", "code"]).as_i64(), Some(-32602));
}

#[test]
fn a_skipped_version_publishes_one_internal_error_and_does_not_run() {
    let mut s = runner();
    let skip = r#"{"jsonrpc":"2.0","method":"cpl/skip","params":{"textDocument":{"uri":"untitled:a","version":1}}}"#;
    assert!(s.handle(&msg(skip)).is_empty());
    open(&mut s, "let x: Int = 1\nprint(x)\n");
    let out = drain(&mut s);
    let p = published(&out);
    let ds = p[0].at(&["diagnostics"]).as_array().unwrap();
    assert_eq!(ds.len(), 1, "{out:?}");
    assert_eq!(ds[0].at(&["code"]).as_str(), Some("E9999"));
    assert_eq!(ds[0].at(&["range", "end", "line"]).as_i64(), Some(0));
    let r = run(&mut s, "", "");
    assert_eq!(r.at(&["error", "code"]).as_i64(), Some(-32603), "{r:?}");
    let r = r#"{"start":{"line":0,"character":13},"end":{"line":0,"character":14}}"#;
    change(&mut s, 2, r, "2");
    let out = drain(&mut s);
    let p = published(&out);
    assert_eq!(p[0].at(&["version"]).as_i64(), Some(2));
    assert_eq!(
        p[0].at(&["diagnostics"]).as_array().map(<[Value]>::len),
        Some(0)
    );
}

#[test]
fn next_names_the_document_version_the_next_tick_works_on() {
    let mut s = started();
    assert_eq!(s.next(), None);
    open(&mut s, "print(1)\n");
    assert_eq!(s.next(), None, "an apply is for no one document");
    s.tick();
    let work = super::Work {
        method: "textDocument/publishDiagnostics",
        uri: "untitled:a".into(),
        version: 1,
        id: None,
    };
    assert_eq!(s.next(), Some(work));
}

fn ask(s: &mut Server, id: i64, method: &str) -> Value {
    let m = format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{"textDocument":{{"uri":"untitled:a"}}}}}}"#
    );
    assert!(s.handle(&msg(&m)).is_empty());
    let out = drain(s);
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(id))
        .unwrap();
    reply.at(&["result"]).clone()
}

#[test]
fn symbols_and_folds_answer_at_the_latest_edit() {
    let mut s = started();
    open(&mut s, "fn f() -> Int:\n    1\n");
    change(
        &mut s,
        2,
        r#"{"start":{"line":0,"character":0},"end":{"line":0,"character":0}}"#,
        "struct P(x: Int)\\n",
    );
    let symbols = ask(&mut s, 5, "textDocument/documentSymbol");
    let names: Vec<_> = (symbols.as_array().unwrap().iter())
        .map(|i| {
            (
                i.at(&["name"]).as_str().unwrap(),
                i.at(&["kind"]).as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(names, [("P", 23), ("f", 12)]);
    let fields = symbols.as_array().unwrap()[0]
        .at(&["children"])
        .as_array()
        .unwrap();
    assert_eq!(fields[0].at(&["name"]).as_str(), Some("x"));
    assert_eq!(fields[0].at(&["kind"]).as_i64(), Some(8));
    assert_eq!(
        symbols.as_array().unwrap()[1]
            .at(&["selectionRange", "start", "line"])
            .as_i64(),
        Some(1)
    );
    let folds = ask(&mut s, 6, "textDocument/foldingRange");
    let fold = &folds.as_array().unwrap()[0];
    assert_eq!(
        (
            fold.at(&["startLine"]).as_i64(),
            fold.at(&["endLine"]).as_i64()
        ),
        (Some(1), Some(2))
    );
}

#[test]
fn formatting_returns_edits_or_null_on_a_broken_file() {
    let mut s = started();
    open(&mut s, "let x=1\nprint(x)\n");
    let edits = ask(&mut s, 5, "textDocument/formatting");
    let edits = edits.as_array().unwrap();
    assert_eq!(edits.len(), 2);
    for (edit, column) in edits.iter().zip([5, 6]) {
        assert_eq!(edit.at(&["newText"]).as_str(), Some(" "));
        for end in ["start", "end"] {
            assert_eq!(edit.at(&["range", end, "line"]).as_i64(), Some(0));
            assert_eq!(edit.at(&["range", end, "character"]).as_i64(), Some(column));
        }
    }
    change(
        &mut s,
        2,
        r#"{"start":{"line":0,"character":0},"end":{"line":0,"character":0}}"#,
        "(",
    );
    assert_eq!(ask(&mut s, 6, "textDocument/formatting"), Value::Null);
}

/// Outside a project the client's `cpl.lineWidth` sets where formatting breaks lines, as
/// the playground's width setting does; a `cp.toml` would win (site-settings).
#[test]
fn formatting_breaks_at_the_clients_line_width_outside_a_project() {
    let mut s = started();
    let long = "let total = add_all(first_value, second_value, third_value, fourth_value)\n";
    open(&mut s, long);
    let asked = |s: &mut Server, id: i64, options: &str| {
        let m = format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"textDocument/formatting","params":{{"textDocument":{{"uri":"untitled:a"}},"options":{{"tabSize":4,"insertSpaces":true{options}}}}}}}"#
        );
        assert!(s.handle(&msg(&m)).is_empty());
        let out = drain(s);
        let reply = out
            .iter()
            .find(|m| m.at(&["id"]).as_i64() == Some(id))
            .unwrap();
        reply.at(&["result"]).as_array().map_or(0, <[_]>::len)
    };
    assert_eq!(asked(&mut s, 2, ""), 0, "fits the default 100 columns");
    assert_eq!(
        asked(&mut s, 3, r#","cpl.lineWidth":300"#),
        0,
        "out of range is ignored"
    );
    assert!(
        asked(&mut s, 4, r#","cpl.lineWidth":40"#) > 0,
        "breaks at 40 columns"
    );
}

#[test]
fn a_structure_request_on_a_closed_document_is_refused() {
    let mut s = started();
    let out = s.handle(&msg(
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"untitled:z"}}}"#,
    ));
    assert_eq!(out[0].at(&["error", "code"]).as_i64(), Some(-32602));
}

fn actions(s: &mut Server, id: i64, line: u32, only: &str) -> Value {
    let m = format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"textDocument/codeAction","params":{{"textDocument":{{"uri":"untitled:a"}},"range":{{"start":{{"line":{line},"character":0}},"end":{{"line":{line},"character":99}}}},"context":{{"diagnostics":[]{only}}}}}}}"#
    );
    assert!(s.handle(&msg(&m)).is_empty());
    let out = drain(s);
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(id))
        .unwrap();
    reply.at(&["result"]).clone()
}

/// A request's range is read against the text it was sent on; an edit before it is answered
/// makes the answer `ContentModified`, never edits at offsets into the newer text (audit B4).
#[test]
fn an_edit_before_a_queued_request_is_answered_makes_it_content_modified() {
    let mut s = started();
    open(&mut s, "let count = 1\nprint(cuont)\n");
    drain(&mut s);
    let m = r#"{"jsonrpc":"2.0","id":9,"method":"textDocument/codeAction","params":{"textDocument":{"uri":"untitled:a"},"range":{"start":{"line":1,"character":0},"end":{"line":1,"character":99}},"context":{"diagnostics":[]}}}"#;
    assert!(s.handle(&msg(m)).is_empty());
    let start = r#"{"start":{"line":0,"character":0},"end":{"line":0,"character":0}}"#;
    let mut out = change(&mut s, 2, start, "\\n\\n");
    out.extend(drain(&mut s));
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(9))
        .unwrap();
    assert_eq!(
        reply.at(&["error", "code"]).as_i64(),
        Some(-32801),
        "{reply:?}"
    );
}

#[test]
fn a_quickfix_previews_the_expression_not_just_the_inserted_suffix() {
    let mut s = started();
    open(&mut s, "let xs = [3, 1, 2]\nprint(xs.max())\n");
    let found = actions(&mut s, 5, 1, "");
    let fixes = found.as_array().unwrap();
    assert_eq!(fixes.len(), 2);
    for (fix, suffix, reason) in [
        (&fixes[0], " ?? -1", "-1 when it is None"),
        (&fixes[1], "!", "it is never None, and traps if it is"),
    ] {
        let preview = fix.at(&["data", "preview"]);
        assert_eq!(
            preview.at(&["code"]).as_str(),
            Some(format!("xs.max(){suffix}").as_str())
        );
        assert_eq!(preview.at(&["when"]).as_str(), Some(reason));
        let edits = fix
            .at(&["edit", "changes", "untitled:a"])
            .as_array()
            .unwrap();
        assert_eq!(edits[0].at(&["newText"]).as_str(), Some(suffix));
    }
}

#[test]
fn a_fix_is_a_preferred_quickfix_on_its_line_only() {
    let mut s = started();
    open(&mut s, "let count = 1\nprint(cuont)\n");
    let found = actions(&mut s, 5, 1, "");
    let fix = &found.as_array().unwrap()[0];
    assert_eq!(fix.at(&["kind"]).as_str(), Some("quickfix"));
    assert!(fix.get("data").is_none());
    assert_eq!(fix.at(&["isPreferred"]).as_bool(), Some(true));
    let edit = &fix
        .at(&["edit", "changes", "untitled:a"])
        .as_array()
        .unwrap()[0];
    assert_eq!(edit.at(&["newText"]).as_str(), Some("count"));
    assert_eq!(edit.at(&["range", "start", "character"]).as_i64(), Some(6));
    assert_eq!(actions(&mut s, 6, 0, ""), Value::Array(vec![]));
    assert_eq!(
        actions(&mut s, 7, 1, r#","only":["refactor"]"#),
        Value::Array(vec![])
    );
    assert_eq!(
        actions(&mut s, 8, 1, r#","only":["quickfix"]"#)
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_client_with_document_changes_gets_a_versioned_edit() {
    let mut s = Server::default();
    s.handle(&msg(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{"workspace":{"workspaceEdit":{"documentChanges":true}}}}}"#,
    ));
    s.handle(&msg(
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    ));
    open(&mut s, "let count = 1\nprint(cuont)\n");
    let found = actions(&mut s, 5, 1, "");
    let doc = found.as_array().unwrap()[0]
        .at(&["edit", "documentChanges"])
        .as_array()
        .unwrap()[0]
        .clone();
    assert_eq!(doc.at(&["textDocument", "version"]).as_i64(), Some(1));
}

/// `definition` answers where the name under the cursor is declared, `null` off a name
/// (lsp.md 6, resolution.md §5).
#[test]
fn definition_answers_the_declarations_location() {
    let mut s = started();
    open(
        &mut s,
        "fn twice(v: Int) -> Int:\n    v * 2\n\nprint(twice(1))\n",
    );
    let mut at = |id: i64, line: u32, character: u32| {
        let m = format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"textDocument/definition","params":{{"textDocument":{{"uri":"untitled:a"}},"position":{{"line":{line},"character":{character}}}}}}}"#
        );
        assert!(s.handle(&msg(&m)).is_empty());
        let out = drain(&mut s);
        let reply = out
            .iter()
            .find(|m| m.at(&["id"]).as_i64() == Some(id))
            .unwrap();
        reply.at(&["result"]).clone()
    };
    let fn_ = at(4, 3, 7);
    assert_eq!(fn_.at(&["uri"]).as_str(), Some("untitled:a"));
    assert_eq!(fn_.at(&["range", "start", "line"]).as_i64(), Some(0));
    assert_eq!(fn_.at(&["range", "start", "character"]).as_i64(), Some(3));
    let param = at(5, 1, 4);
    assert_eq!(param.at(&["range", "start", "character"]).as_i64(), Some(9));
    assert_eq!(at(6, 2, 0), Value::Null);
}

/// A std name's definition is its module's `file:///std/` URI in the browser, where the site
/// shows its docs, and nothing natively, where std is no file (lsp.md 3).
#[test]
fn definition_in_std_answers_its_module_uri() {
    let ask = |mut s: Server| {
        open(&mut s, "print(gcd(4, 6))\n");
        let m = r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{"textDocument":{"uri":"untitled:a"},"position":{"line":0,"character":7}}}"#;
        assert!(s.handle(&msg(m)).is_empty());
        let out = drain(&mut s);
        let reply = out.iter().find(|m| m.at(&["id"]).as_i64() == Some(4));
        reply.unwrap().at(&["result"]).clone()
    };
    let browser = ask(started());
    assert_eq!(browser.at(&["uri"]).as_str(), Some("file:///std/math.cp"));
    assert!(browser.at(&["range", "start", "line"]).as_i64() > Some(0));
    let mut native = Server::new(cpl_api::Workspace::closed());
    native.handle(&msg(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
    ));
    native.handle(&msg(
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    ));
    assert_eq!(ask(native), Value::Null);
}

/// Library root `std`'s definition is std's `file:///std/` directory in the browser, where the
/// site shows std's docs index, and nothing natively (navigation.md 1).
#[test]
fn definition_of_the_std_root_answers_std_s_directory() {
    let ask = |mut s: Server| {
        open(&mut s, "use std.math.{gcd}\nprint(gcd(4, 6))\n");
        let m = r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{"textDocument":{"uri":"untitled:a"},"position":{"line":0,"character":5}}}"#;
        assert!(s.handle(&msg(m)).is_empty());
        let out = drain(&mut s);
        let reply = out.iter().find(|m| m.at(&["id"]).as_i64() == Some(4));
        reply.unwrap().at(&["result"]).clone()
    };
    let browser = ask(started());
    assert_eq!(
        browser.at(&["uri"]).as_str(),
        Some("file:///std/"),
        "{browser:?}"
    );
    assert_eq!(browser.at(&["range", "start", "line"]).as_i64(), Some(0));
    let mut native = Server::new(cpl_api::Workspace::closed());
    native.handle(&msg(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
    ));
    native.handle(&msg(
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    ));
    assert_eq!(ask(native), Value::Null);
}

/// `hover` answers markdown with the declaration's head and doc (lsp.md 7).
#[test]
fn hover_answers_the_head_and_doc() {
    let mut s = started();
    open(
        &mut s,
        "/// Doubles `v`.\nfn twice(v: Int) -> Int:\n    v * 2\n\nprint(twice(1))\n",
    );
    let m = r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/hover","params":{"textDocument":{"uri":"untitled:a"},"position":{"line":4,"character":7}}}"#;
    assert!(s.handle(&msg(m)).is_empty());
    let out = drain(&mut s);
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(4))
        .unwrap();
    let value = reply
        .at(&["result", "contents", "value"])
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        value,
        "```cpl\nfn twice(v: Int) -> Int\n```\n\nDoubles `v`."
    );
    assert_eq!(
        reply
            .at(&["result", "range", "start", "character"])
            .as_i64(),
        Some(6)
    );
}

/// `references` and `documentHighlight` list the uses of the name under the cursor, writes
/// told apart (lsp.md 7).
#[test]
fn references_and_highlights_list_the_uses() {
    let mut s = started();
    open(
        &mut s,
        "fn f(k: Int) -> Int:\n    var s = k\n    s += 1\n    s\n",
    );
    let mut ask_at = |id: i64, method: &str, extra: &str| {
        let m = format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{"textDocument":{{"uri":"untitled:a"}},"position":{{"line":3,"character":4}}{extra}}}}}"#
        );
        assert!(s.handle(&msg(&m)).is_empty());
        let out = drain(&mut s);
        let reply = out
            .iter()
            .find(|m| m.at(&["id"]).as_i64() == Some(id))
            .unwrap();
        reply.at(&["result"]).as_array().unwrap().to_vec()
    };
    let lines = |vs: &[Value]| {
        (vs.iter())
            .map(|v| v.at(&["range", "start", "line"]).as_i64().unwrap())
            .collect::<Vec<_>>()
    };
    let refs = ask_at(
        4,
        "textDocument/references",
        r#","context":{"includeDeclaration":false}"#,
    );
    assert_eq!(lines(&refs), [2, 3]);
    let all = ask_at(
        5,
        "textDocument/references",
        r#","context":{"includeDeclaration":true}"#,
    );
    assert_eq!(lines(&all), [1, 2, 3]);
    let marks = ask_at(6, "textDocument/documentHighlight", "");
    let kinds: Vec<_> = marks
        .iter()
        .map(|m| m.at(&["kind"]).as_i64().unwrap())
        .collect();
    assert_eq!(kinds, [2, 3, 2]);
}

#[test]
fn completion_lists_a_holes_members_before_a_valid_line() {
    let mut s = started();
    open(
        &mut s,
        "struct P(x: Int, y: Int)\nfn f(p: P) -> Int:\n    let a = p.\n    1\nprint(f(P(x: 1, y: 2)))\n",
    );
    let m = r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/completion","params":{"textDocument":{"uri":"untitled:a"},"position":{"line":2,"character":14}}}"#;
    assert!(s.handle(&msg(m)).is_empty());
    let out = drain(&mut s);
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(5))
        .unwrap();
    assert_eq!(reply.at(&["result", "isIncomplete"]).as_bool(), Some(false));
    let items = reply.at(&["result", "items"]).as_array().unwrap();
    let labels: Vec<_> = items
        .iter()
        .filter_map(|i| i.at(&["label"]).as_str())
        .collect();
    assert_eq!(labels[..2], ["x", "y"], "{labels:?}");
    let x = &items[0];
    assert!(x.at(&["callEmpty"]).is_null());
    assert_eq!(x.at(&["kind"]).as_i64(), Some(5));
    assert_eq!(x.at(&["sortText"]).as_str(), Some("000000"));
    assert_eq!(x.at(&["detail"]).as_str(), Some("P.x: Int"));
    let range = x.at(&["textEdit", "range"]);
    assert_eq!(range.at(&["start", "line"]).as_u32(), Some(2));
    assert_eq!(range.at(&["start", "character"]).as_u32(), Some(14));
    assert_eq!(range.at(&["end", "character"]).as_u32(), Some(14));
    let m = r#"{"jsonrpc":"2.0","id":6,"method":"textDocument/completion","params":{"textDocument":{"uri":"untitled:a"},"position":{"line":3,"character":5}}}"#;
    assert!(s.handle(&msg(m)).is_empty());
    let out = drain(&mut s);
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(6))
        .unwrap();
    assert!(reply.at(&["result"]).is_null(), "off a hole: {reply:?}");
}

#[test]
fn completion_distinguishes_calls_with_and_without_required_arguments_from_getters() {
    let mut s = started();
    open(&mut s, "var xs = [3, 1, 2]\nxs.\n");
    let m = request(
        7,
        "textDocument/completion",
        r#","position":{"line":1,"character":3}"#,
    );
    assert!(s.handle(&m).is_empty());
    let out = drain(&mut s);
    let items = reply_to(&out, 7)[0]
        .at(&["result", "items"])
        .as_array()
        .unwrap();
    let call = |name| {
        let item = items
            .iter()
            .find(|i| i.at(&["label"]).as_str() == Some(name))
            .unwrap();
        assert_eq!(item.at(&["textEdit", "newText"]).as_str(), Some(name));
        item.at(&["callEmpty"]).as_bool()
    };
    assert_eq!(call("push"), Some(false));
    assert_eq!(call("pop"), Some(true));
    assert_eq!(call("sort"), Some(true));
    assert_eq!(call("len"), None);
}

#[test]
fn signature_help_names_the_callee_and_its_active_parameter() {
    let mut s = Server::default();
    let out = s.handle(&msg(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
    ));
    let caps = out[0].at(&["result", "capabilities", "signatureHelpProvider"]);
    let triggers = caps.at(&["triggerCharacters"]).as_array().unwrap();
    assert_eq!(triggers.len(), 2);
    let mut s = started();
    open(
        &mut s,
        "/// Adds.\nfn add(a: Int, b: Int) -> Int = a + b\nlet x = add(1, \nprint(x)\n",
    );
    drain(&mut s);
    let m = r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":"untitled:a"},"position":{"line":2,"character":15}}}"#;
    assert!(s.handle(&msg(m)).is_empty());
    let out = drain(&mut s);
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(7))
        .unwrap();
    let help = reply.at(&["result"]);
    let sig = &help.at(&["signatures"]).as_array().unwrap()[0];
    assert_eq!(
        sig.at(&["label"]).as_str(),
        Some("fn add(a: Int, b: Int) -> Int")
    );
    let params = sig.at(&["parameters"]).as_array().unwrap();
    let offsets: Vec<_> = (params.iter())
        .map(|p| {
            p.at(&["label"])
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(offsets, [vec![7, 13], vec![15, 21]]);
    assert_eq!(help.at(&["activeParameter"]).as_i64(), Some(1));
    assert_eq!(sig.at(&["documentation", "value"]).as_str(), Some("Adds."));
    let m = r#"{"jsonrpc":"2.0","id":8,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":"untitled:a"},"position":{"line":3,"character":0}}}"#;
    assert!(s.handle(&msg(m)).is_empty());
    let out = drain(&mut s);
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(8))
        .unwrap();
    assert!(reply.at(&["result"]).is_null(), "off a call: {reply:?}");
}

/// `prepareRename` gives the name under the cursor and `rename` every name of what it names;
/// a std name fails with `RequestFailed` (lsp.md 7).
#[test]
fn rename_edits_every_name_and_refuses_std() {
    let mut s = started();
    open(
        &mut s,
        "fn f(k: Int) -> Int:\n    var s = k\n    s += 1\n    max(s, 0)\n",
    );
    let mut ask = |id: i64, method: &str, line: i64, character: i64, extra: &str| {
        let m = format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{"textDocument":{{"uri":"untitled:a"}},"position":{{"line":{line},"character":{character}}}{extra}}}}}"#
        );
        assert!(s.handle(&msg(&m)).is_empty());
        let out = drain(&mut s);
        (out.into_iter())
            .find(|m| m.at(&["id"]).as_i64() == Some(id))
            .unwrap()
    };
    let prep = ask(2, "textDocument/prepareRename", 2, 4, "");
    assert_eq!(prep.at(&["result", "placeholder"]).as_str(), Some("s"));
    assert_eq!(
        prep.at(&["result", "range", "start", "line"]).as_i64(),
        Some(2)
    );
    let edit = ask(3, "textDocument/rename", 2, 4, r#","newName":"total""#);
    let edits = edit
        .at(&["result", "changes", "untitled:a"])
        .as_array()
        .unwrap();
    let lines: Vec<_> = (edits.iter())
        .map(|e| {
            assert_eq!(e.at(&["newText"]).as_str(), Some("total"));
            e.at(&["range", "start", "line"]).as_i64().unwrap()
        })
        .collect();
    assert_eq!(lines, [1, 2, 3]);
    let std = ask(4, "textDocument/prepareRename", 3, 5, "");
    assert_eq!(std.at(&["error", "code"]).as_i64(), Some(-32803));
    let keyword = ask(5, "textDocument/rename", 2, 4, r#","newName":"fn""#);
    assert_eq!(keyword.at(&["error", "code"]).as_i64(), Some(-32803));
}

/// `semanticTokens/full` gives each name its legend type, each token relative to the one
/// before; a param is `readonly`, and a std fn and a core type `defaultLibrary`.
#[test]
fn semantic_tokens_say_what_each_name_is() {
    let mut s = started();
    open(&mut s, "fn f(a: Int) -> Int = a\nprint(f(1))\n");
    let got = ask(&mut s, 2, "textDocument/semanticTokens/full");
    let data: Vec<i64> = (got.at(&["data"]).as_array().unwrap().iter())
        .map(|v| v.as_i64().unwrap())
        .collect();
    #[rustfmt::skip]
    let want = [
        0, 3, 1, 2, 1,
        0, 2, 1, 6, 3,
        0, 3, 3, 1, 8,
        0, 8, 3, 1, 8,
        0, 6, 1, 6, 2,
        1, 0, 5, 2, 8,
        0, 6, 1, 2, 0,
    ];
    assert_eq!(data, want);
}

/// An edit drops a queued `semanticTokens/full` and answers it `ContentModified` at once, while a
/// queued hover stays and answers (lsp.md 5).
#[test]
fn an_edit_drops_queued_semantic_tokens() {
    let mut s = started();
    open(&mut s, "let a = 1\nprint(a)\n");
    drain(&mut s);
    let tokens = r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":"untitled:a"}}}"#;
    assert!(s.handle(&msg(tokens)).is_empty());
    let hover = r#"{"jsonrpc":"2.0","id":8,"method":"textDocument/hover","params":{"textDocument":{"uri":"untitled:a"},"position":{"line":1,"character":6}}}"#;
    assert!(s.handle(&msg(hover)).is_empty());
    let edit = r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"untitled:a","version":2},"contentChanges":[{"range":{"start":{"line":0,"character":8},"end":{"line":0,"character":9}},"text":"2"}]}}"#;
    let out = s.handle(&msg(edit));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].at(&["id"]).as_i64(), Some(7));
    assert_eq!(out[0].at(&["error", "code"]).as_i64(), Some(-32801));
    let later = drain(&mut s);
    assert!(later.iter().all(|m| m.at(&["id"]).as_i64() != Some(7)));
    assert!(later.iter().any(|m| m.at(&["id"]).as_i64() == Some(8)));
}

fn request(id: i64, method: &str, rest: &str) -> Value {
    msg(&format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{"textDocument":{{"uri":"untitled:a"}}{rest}}}}}"#
    ))
}

fn hover_at(id: i64, line: u32, character: u32) -> Value {
    let at = format!(r#","position":{{"line":{line},"character":{character}}}"#);
    request(id, "textDocument/hover", &at)
}

fn reply_to(out: &[Value], id: i64) -> Vec<&Value> {
    (out.iter())
        .filter(|m| m.at(&["id"]).as_i64() == Some(id))
        .collect()
}

const TOP: &str = r#"{"start":{"line":0,"character":0},"end":{"line":0,"character":0}}"#;

#[test]
fn type_hints_only_follow_inferred_bindings_in_range() {
    let mut s = started();
    open(
        &mut s,
        "let before = 0\nvar n = 1\nlet explicit: Int = n\nlet (x, y) = (n, true)\nlet after = x\n",
    );
    let range = r#","range":{"start":{"line":1,"character":0},"end":{"line":4,"character":0}}"#;
    assert!(s
        .handle(&request(7, "textDocument/inlayHint", range))
        .is_empty());
    let out = drain(&mut s);
    let reply = reply_to(&out, 7)[0];
    assert_eq!(
        reply.at(&["result"]),
        &msg(r#"[
        {"kind":1,"label":": Int","position":{"line":1,"character":5}},
        {"kind":1,"label":": Int","position":{"line":3,"character":6}},
        {"kind":1,"label":": Bool","position":{"line":3,"character":9}}
    ]"#)
    );
}

/// An edit takes every queued answer about the whole old text: each is answered
/// `ContentModified` as the edit comes, and nothing else after.
#[test]
fn an_edit_supersedes_every_queued_whole_text_request() {
    let mut s = started();
    open(&mut s, "fn f(k: Int) -> Int:\n    k\nprint(f(1))\n");
    drain(&mut s);
    let range = r#","range":{"start":{"line":0,"character":0},"end":{"line":0,"character":9}},"context":{"diagnostics":[]}"#;
    let asks = [
        request(
            1,
            "textDocument/formatting",
            r#","options":{"tabSize":4,"insertSpaces":true}"#,
        ),
        request(2, "textDocument/codeAction", range),
        request(
            3,
            "textDocument/rename",
            r#","position":{"line":1,"character":4},"newName":"n""#,
        ),
        request(4, "textDocument/semanticTokens/full", ""),
        request(5, "textDocument/inlayHint", range),
    ];
    for ask in &asks {
        assert!(s.handle(ask).is_empty());
    }
    let out = change(&mut s, 2, TOP, "\\n");
    for id in 1..=5 {
        let got = reply_to(&out, id);
        assert_eq!(got.len(), 1, "{id}: {out:?}");
        assert_eq!(got[0].at(&["error", "code"]).as_i64(), Some(-32801));
    }
    let later = drain(&mut s);
    assert!(
        (1..=5).all(|id| reply_to(&later, id).is_empty()),
        "{later:?}"
    );
}

/// A position request queued before an edit answers at its revision: its positions were read
/// against the text before the edit, and so is its answer.
#[test]
fn a_hover_queued_before_an_edit_answers_at_its_revision() {
    let mut s = started();
    open(&mut s, "let a = 1\nprint(a)\n");
    drain(&mut s);
    assert!(s.handle(&hover_at(8, 1, 6)).is_empty());
    assert!(change(&mut s, 2, TOP, "\\n\\n").is_empty());
    let out = drain(&mut s);
    let got = reply_to(&out, 8);
    assert_eq!(got.len(), 1, "{out:?}");
    assert_eq!(
        got[0].at(&["result", "range", "start", "line"]).as_i64(),
        Some(1)
    );
}

/// Edits queued around a request each make their own revision, so the request's answer reads
/// the text it was asked on, not the later one.
#[test]
fn a_request_between_two_queued_edits_reads_the_text_between_them() {
    let mut s = started();
    open(&mut s, "let a = 1\nprint(a)\n");
    drain(&mut s);
    assert!(change(&mut s, 2, TOP, "\\n").is_empty());
    assert!(s.handle(&hover_at(5, 2, 6)).is_empty());
    assert!(change(&mut s, 3, TOP, "\\n").is_empty());
    let out = drain(&mut s);
    let got = reply_to(&out, 5);
    assert_eq!(
        got[0].at(&["result", "range", "start", "line"]).as_i64(),
        Some(2),
        "{out:?}"
    );
}

#[test]
fn cancel_request_drops_a_queued_request_with_request_cancelled() {
    let mut s = started();
    open(&mut s, "let a = 1\nprint(a)\n");
    drain(&mut s);
    assert!(s.handle(&hover_at(6, 1, 6)).is_empty());
    assert!(s.handle(&hover_at(7, 1, 6)).is_empty());
    let cancel = msg(r#"{"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":6}}"#);
    let out = s.handle(&cancel);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].at(&["id"]).as_i64(), Some(6));
    assert_eq!(out[0].at(&["error", "code"]).as_i64(), Some(-32800));
    let later = drain(&mut s);
    assert!(reply_to(&later, 6).is_empty());
    assert_eq!(reply_to(&later, 7).len(), 1);
    assert!(
        s.handle(&cancel).is_empty(),
        "an answered request is not cancelled twice"
    );
}

/// A task an edit supersedes, taken before the edit and run after it applied, is cancelled at
/// the database and answers `ContentModified`.
#[test]
fn a_running_superseded_task_answers_content_modified() {
    let mut s = started();
    open(&mut s, "let a = 1\nprint(a)\n");
    drain(&mut s);
    assert!(s
        .handle(&request(4, "textDocument/semanticTokens/full", ""))
        .is_empty());
    let super::Step::Task(tokens) = s.step() else {
        panic!("the tokens are next");
    };
    assert!(change(&mut s, 2, TOP, "\\n").is_empty());
    assert!(
        matches!(s.step(), super::Step::Applied),
        "tokens do not hold an edit back"
    );
    let out = s.finish(tokens.run(&cpl_api::Cancel::default()));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].at(&["error", "code"]).as_i64(), Some(-32801));
}

/// A position task holds back the edit after it until it finishes, and then answers.
#[test]
fn a_running_hover_holds_back_the_next_edit_and_answers() {
    let mut s = started();
    open(&mut s, "let a = 1\nprint(a)\n");
    drain(&mut s);
    assert!(s.handle(&hover_at(3, 1, 6)).is_empty());
    let super::Step::Task(hover) = s.step() else {
        panic!("the hover is next");
    };
    assert!(change(&mut s, 2, TOP, "\\n").is_empty());
    assert!(matches!(s.step(), super::Step::Wait));
    let out = s.finish(hover.run(&cpl_api::Cancel::default()));
    assert!(out[0].get("result").is_some(), "{out:?}");
    assert!(matches!(s.step(), super::Step::Applied));
}

/// Diagnostics computed for a version an edit replaced are never published.
#[test]
fn diagnostics_finishing_after_an_edit_are_not_published() {
    let mut s = started();
    open(&mut s, "print(x)\n");
    assert!(matches!(s.step(), super::Step::Applied));
    let super::Step::Task(diagnose) = s.step() else {
        panic!("the diagnostics are next");
    };
    let r = r#"{"start":{"line":0,"character":6},"end":{"line":0,"character":7}}"#;
    assert!(change(&mut s, 2, r, "1").is_empty());
    assert!(s
        .finish(diagnose.run(&cpl_api::Cancel::default()))
        .is_empty());
    let out = drain(&mut s);
    let p = published(&out);
    assert_eq!(p.len(), 1, "{out:?}");
    assert_eq!(p[0].at(&["version"]).as_i64(), Some(2));
}

/// `lsp.t-initialize`: the reply advertises exactly what lsp.md §2 lists, byte for byte, and
/// names the build it came from.
#[test]
fn initialize_advertises_exactly_the_listed_capabilities() {
    let mut s = Server::default();
    let out = s.handle(&msg(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
    ));
    let want = INITIALIZED.replace("VERSION", cpl_build_id::VERSION);
    assert_eq!(cpl_json::to_string(&out[0]), want);
}

const INITIALIZED: &str = r#"{"id":1,"jsonrpc":"2.0","result":{"capabilities":{"codeActionProvider":{"codeActionKinds":["quickfix"]},"completionProvider":{"resolveProvider":false,"triggerCharacters":["."]},"definitionProvider":true,"documentFormattingProvider":true,"documentHighlightProvider":true,"documentSymbolProvider":true,"foldingRangeProvider":true,"hoverProvider":true,"inlayHintProvider":true,"positionEncoding":"utf-16","referencesProvider":true,"renameProvider":{"prepareProvider":true},"semanticTokensProvider":{"full":true,"legend":{"tokenModifiers":["declaration","readonly","mutable","defaultLibrary"],"tokenTypes":["keyword","type","function","method","property","variable","parameter","enumMember","number","string","comment","operator","decorator","domain","typeParameter","namespace"]},"range":false},"signatureHelpProvider":{"retriggerCharacters":[")"],"triggerCharacters":["(",","]},"textDocumentSync":{"change":2,"openClose":true}},"serverInfo":{"name":"cpl","version":"VERSION"}}}"#;

#[test]
fn a_change_without_a_version_drops_the_document_and_says_so() {
    let mut s = started();
    open(&mut s, "print(1)\n");
    drain(&mut s);
    let m = r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"untitled:a"},"contentChanges":[{"text":"print(2)\n"}]}}"#;
    let out = s.handle(&msg(m));
    assert!(
        out.iter()
            .any(|m| m.at(&["params", "type"]).as_i64() == Some(1)),
        "{out:?}"
    );
    let hover = s.handle(&hover_at(3, 0, 1));
    assert_eq!(
        hover[0].at(&["error", "code"]).as_i64(),
        Some(-32602),
        "dropped: {hover:?}"
    );
}

#[test]
fn a_non_increasing_version_is_applied_and_logged() {
    let mut s = started();
    open(&mut s, "print(1)\n");
    drain(&mut s);
    let r = r#"{"start":{"line":0,"character":6},"end":{"line":0,"character":7}}"#;
    let out = change(&mut s, 1, r, "x");
    let warned = (out.iter()).filter(|m| m.at(&["params", "type"]).as_i64() == Some(2));
    assert_eq!(warned.count(), 1, "{out:?}");
    let out = drain(&mut s);
    let p = published(&out);
    assert_eq!(p.len(), 1, "the edit applied: {out:?}");
    assert_eq!(p[0].at(&["version"]).as_i64(), Some(1));
}

#[test]
fn a_server_not_allowed_to_run_refuses_cpl_run() {
    let mut s = started();
    open(&mut s, "print(1)\n");
    let m = r#"{"jsonrpc":"2.0","id":9,"method":"cpl/run","params":{"textDocument":{"uri":"untitled:a"},"stdin":""}}"#;
    let out = s.handle(&msg(m));
    assert_eq!(
        out[0].at(&["error", "code"]).as_i64(),
        Some(-32601),
        "{out:?}"
    );
    assert!(drain(&mut s)
        .iter()
        .all(|m| m.at(&["id"]).as_i64() != Some(9)));
}

#[test]
fn run_limits_are_clamped_to_the_server_maxima() {
    let most = cpl_api::Limits::default();
    let asked = |limits: &str| {
        crate::run::input(&msg(&format!(r#"{{"stdin":"","limits":{limits}}}"#))).limits
    };
    let huge = asked(r#"{"steps":9223372036854775807,"outputBytes":9223372036854775807}"#);
    assert_eq!((huge.steps, huge.output), (most.steps, most.output));
    let low = asked(r#"{"steps":-5,"outputBytes":10}"#);
    assert_eq!((low.steps, low.output), (0, 10));
    let none = asked("{}");
    assert_eq!((none.steps, none.output), (most.steps, most.output));
}

/// The editor formats a file as `cpl fmt` does: in the `[fmt]` of the `cp.toml` nearest it
/// (`api.fmt-same-as-cli`, audit S12).
#[test]
fn formatting_uses_the_style_of_the_nearest_cp_toml() {
    let dir = std::env::temp_dir().join(format!("cpl-lsp-style-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[fmt]\nindent_width = 2\n").unwrap();
    let path = dir.join("src/a.cp");
    let text = "if true:\n    print(1)\n";
    std::fs::write(&path, text).unwrap();
    let mut s = Server::new(cpl_api::Workspace::disk());
    let uri = format!("file://{}", path.display());
    let open = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"cpl","version":1,"text":"if true:\n    print(1)\n"}}}}}}"#
    );
    let format = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/formatting","params":{{"textDocument":{{"uri":"{uri}"}},"options":{{"tabSize":4,"insertSpaces":true}}}}}}"#
    );
    s.handle(&msg(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
    ));
    s.handle(&msg(
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    ));
    s.handle(&msg(&open));
    s.handle(&msg(&format));
    let out = drain(&mut s);
    let reply = out
        .iter()
        .find(|m| m.at(&["id"]).as_i64() == Some(2))
        .expect("a reply");
    let edits = reply.at(&["result"]).as_array().expect("edits");
    assert_eq!(edits.len(), 1, "{reply:?}");
    assert_eq!(edits[0].at(&["newText"]).as_str(), Some("  "));
    for (end, column) in [("start", 0), ("end", 4)] {
        assert_eq!(edits[0].at(&["range", end, "line"]).as_i64(), Some(1));
        assert_eq!(
            edits[0].at(&["range", end, "character"]).as_i64(),
            Some(column)
        );
    }
    let mut cli = cpl_api::Workspace::disk();
    let file = cpl_api::FileId::new(&path.display().to_string());
    cli.apply(vec![cpl_api::Change::SetText {
        file: file.clone(),
        text: text.into(),
    }]);
    assert_eq!(
        cli.snapshot().file(&file).unwrap().format().unwrap(),
        "if true:\n  print(1)\n"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn stress_uses_document_roles_and_repeatable_bounded_runs() {
    let mut server = runner();
    open(&mut server, "// λ\nfn fast(n: Int) -> Int = n + 1\n@alt(fast)\nfn slow(n: Int) -> Int = n + 2\nlet n: 1..=8 = read()\nprint(fast(n))\n@alt(program)\nfn other(): print(7)\n");
    let mut stress = |action: &str| run(&mut server, "4", &format!(r#","stress":{{{action}}}"#));
    let plan = stress(r#""action":"plan""#);
    let choices = plan.at(&["result", "choices"]).as_array().unwrap();
    assert_eq!(choices.len(), 2, "{plan}");
    assert_eq!(choices[1].at(&["solution"]).as_i64(), Some(8));
    assert_eq!(
        stress(r#""action":"brute","name":"slow""#)
            .at(&["result", "stdout"])
            .as_str(),
        Some("6\n")
    );
    assert_eq!(
        stress(r#""action":"brute","name":"other""#)
            .at(&["result", "stdout"])
            .as_str(),
        Some("7\n")
    );
    let draw = stress(r#""action":"generate","seed":1412,"index":0"#);
    assert_eq!(
        draw.at(&["result", "kind"]).as_str(),
        Some("generated"),
        "{draw}"
    );
    assert_eq!(
        run(&mut server, "4", "").at(&["result", "stdout"]).as_str(),
        Some("5\n")
    );
    change(&mut server, 2, TOP, "@gen fn input(): print(gen(1..=8))\\n");
    let request = r#","stress":{"action":"generate","seed":1412,"index":1}"#;
    let draw = run(&mut server, "", request);
    assert_eq!(
        draw.at(&["result", "status"]).as_str(),
        Some("exit"),
        "{draw}"
    );
    assert_eq!(draw, run(&mut server, "", request));
    let limited = run(
        &mut server,
        "",
        &format!(r#"{request},"limits":{{"outputBytes":0}}"#),
    );
    assert_eq!(limited.at(&["result", "truncated"]).as_bool(), Some(true));
}

#[test]
fn stress_roots_skip_solution_only_runtime_domains() {
    let mut server = runner();
    open(&mut server, "let n: Int = read()\ndomain K = 0..n\nprint(K.count)\n@alt(program)\nfn other(): print(7)\n@gen fn input(): print(3)\n");
    for (step, expected) in [
        (r#""action":"brute","name":"other""#, "7\n"),
        (r#""action":"generate","seed":1,"index":0"#, "3\n"),
    ] {
        let result = run(&mut server, "", &format!(r#","stress":{{{step}}}"#));
        assert_eq!(
            result.at(&["result", "stdout"]).as_str(),
            Some(expected),
            "{result}"
        );
    }
}
