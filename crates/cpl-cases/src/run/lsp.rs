//! Exercise the public stdio transport. Judge only the requested reply, so
//! initialization capabilities and unrelated diagnostics cannot satisfy a case.
use super::*;
use cpl_json::{obj, Value};
use std::fmt::Write;

const URI: &str = "untitled:case.cp";

fn position(line: usize, col: usize) -> Value {
    obj([("line", line.into()), ("character", col.into())])
}

fn cursor(text: &str, needle: &str) -> Option<Value> {
    let (left, right) = needle.split_once('|')?;
    let pattern = format!("{left}{right}");
    text.lines().enumerate().find_map(|(line, s)| {
        if s.trim_start().starts_with("//") {
            return None;
        }
        let at = s.find(&pattern)? + left.len();
        Some(position(line, s[..at].encode_utf16().count()))
    })
}

fn frame(input: &mut String, msg: Value) {
    let body = msg.to_string();
    write!(input, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
}

fn session(query: &str, text: &str) -> Option<String> {
    let mut input = String::new();
    frame(
        &mut input,
        obj([
            ("jsonrpc", "2.0".into()),
            ("id", 1.into()),
            ("method", "initialize".into()),
            (
                "params",
                obj([
                    ("capabilities", obj([])),
                    (
                        "initializationOptions",
                        obj([("stdSourceRoot", "file:///".into())]),
                    ),
                ]),
            ),
        ]),
    );
    frame(
        &mut input,
        obj([
            ("jsonrpc", "2.0".into()),
            ("method", "initialized".into()),
            ("params", obj([])),
        ]),
    );
    let doc = obj([
        ("uri", URI.into()),
        ("version", 1.into()),
        ("languageId", "cpl".into()),
        ("text", text.into()),
    ]);
    frame(
        &mut input,
        obj([
            ("jsonrpc", "2.0".into()),
            ("method", "textDocument/didOpen".into()),
            ("params", obj([("textDocument", doc)])),
        ]),
    );
    let (feature, needle) = query.split_once(' ').unwrap_or((query, ""));
    let (method, param) = match feature {
        "diagnostics" => return Some(input),
        "inlay" => {
            let line = text.split('\n').next_back()?;
            let end = position(text.matches('\n').count(), line.encode_utf16().count());
            (
                "inlayHint",
                ("range", obj([("start", position(0, 0)), ("end", end)])),
            )
        }
        "formatting" => (
            "formatting",
            (
                "options",
                obj([("tabSize", 4.into()), ("insertSpaces", true.into())]),
            ),
        ),
        _ => (feature, ("position", cursor(text, needle)?)),
    };
    let params = obj([("textDocument", obj([("uri", URI.into())])), param]);
    frame(
        &mut input,
        obj([
            ("jsonrpc", "2.0".into()),
            ("id", 2.into()),
            ("method", format!("textDocument/{method}").into()),
            ("params", params),
        ]),
    );
    Some(input)
}

fn reply(mut stream: &str, diagnostics: bool) -> Option<Value> {
    while !stream.is_empty() {
        let (header, rest) = stream.split_once("\r\n\r\n")?;
        let size = header.strip_prefix("Content-Length: ")?.parse().ok()?;
        let (body, tail) = rest.split_at_checked(size)?;
        stream = tail;
        let message = cpl_json::parse(body).ok()?;
        if diagnostics {
            if message.at(&["method"]).as_str() == Some("textDocument/publishDiagnostics")
                && message.at(&["params", "uri"]).as_str() == Some(URI)
            {
                return Some(message);
            }
        } else if message.at(&["id"]).as_i64() == Some(2) {
            return Some(message);
        }
    }
    None
}

// LSP edits all refer to the original document, in UTF-16 code units.
fn offset(text: &str, pos: &Value) -> Option<usize> {
    let line = usize::try_from(pos.get("line")?.as_u64()?).ok()?;
    let col = usize::try_from(pos.get("character")?.as_u64()?).ok()?;
    let start = match line {
        0 => 0,
        n => text.match_indices('\n').nth(n - 1)?.0 + 1,
    };
    let row = text[start..].split('\n').next()?.trim_end_matches('\r');
    let mut units = 0;
    for (at, ch) in row.char_indices() {
        if col == units {
            return Some(start + at);
        }
        units += ch.len_utf16();
    }
    (units == col).then_some(start + row.len())
}

fn formatted(text: &str, result: &Value) -> Option<String> {
    let mut edits = Vec::new();
    for edit in result.as_array()? {
        let start = offset(text, edit.at(&["range", "start"]))?;
        let end = offset(text, edit.at(&["range", "end"]))?;
        edits.push((start, end, edit.get("newText")?.as_str()?));
    }
    edits.sort_by_key(|&(start, end, _)| (start, end));
    let mut out = String::new();
    let mut from = 0;
    for (start, end, new) in edits {
        if end < start {
            return None;
        }
        out.push_str(text.get(from..start)?);
        out.push_str(new);
        from = end;
    }
    out.push_str(text.get(from..)?);
    // Exclude the case's own has/lacks assertions.
    Some(
        out.lines()
            .skip_while(|s| s.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

pub(super) fn query(query: &str, text: &str, limit: Duration) -> (Vec<Said>, String, String) {
    let fail = |kind, detail| (vec![check(kind, detail)], String::new(), String::new());
    let Some(input) = session(query, text) else {
        return fail("bad-header", format!("no cursor for {query}"));
    };
    let mut cmd = std::process::Command::new(&cfg().bin);
    cmd.args(["--cli", "lsp", "--stdio"]);
    let raw = run_within(cmd, input.as_bytes(), limit);
    // EOF drains outstanding requests and exits 1 without a shutdown handshake.
    match raw.status {
        None => return fail("timeout", "language server timed out".into()),
        Some(1) => {}
        _ => {
            return fail(
                "crash",
                format!("server exit {:?}: {}", raw.status, raw.stderr),
            )
        }
    }
    let Some(message) = reply(&raw.stdout, query == "diagnostics") else {
        return fail(
            "wrong-output",
            format!("missing {query} response: {}", raw.stderr),
        );
    };
    if let Some(error) = message.get("error") {
        return fail("wrong-output", error.to_string());
    }
    let output = if query == "formatting" {
        let Some(code) = formatted(text, message.at(&["result"])) else {
            return fail("wrong-output", "invalid formatting edits".into());
        };
        code
    } else {
        message.to_string().replace(URI, "<case>")
    };
    (vec![check("pass", String::new())], output.clone(), output)
}

#[test]
fn positions_count_utf16_and_skip_the_needle_in_the_header() {
    let text = "// tool: lsp hover x|s\nlet s = \"𝄞\"; print(xs)\n";
    let pos = cursor(text, "x|s").unwrap();
    assert_eq!(pos, position(1, 21));
    assert_eq!(offset(text, &pos), Some(text.rfind("xs").unwrap() + 1));
    assert_eq!(offset(text, &position(1, 10)), None);
}
