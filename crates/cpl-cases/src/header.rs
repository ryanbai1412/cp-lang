//! A case's header: the `// expect: ...` first line and the `// <key> ...` lines under it
//! (spec/conformance/README.md).

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expect {
    Ok,
    OkOutput(String),
    /// `module` is `program` for the case's own text, else the `// file:` module it's marked in.
    Diag {
        code: String,
        module: String,
        line: usize,
    },
    Trap {
        code: String,
        line: usize,
    },
    Exit(i32),
}

/// Standard input from an optional `// input: "..."` header line, escaped like `output "..."`.
pub fn header_input(text: &str) -> Vec<u8> {
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix("//") else {
            break;
        };
        let Some(quoted) = rest.trim_start().strip_prefix("input:") else {
            continue;
        };
        let quoted = quoted.trim();
        let body = quoted
            .strip_prefix('"')
            .and_then(|q| q.strip_suffix('"'))
            .unwrap_or(quoted);
        return unescape_python_like(body).into_bytes();
    }
    Vec::new()
}

/// Every `// <key> ...` header value, in order.
pub fn header_values<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix("//") else {
            break;
        };
        if let Some(v) = rest.trim_start().strip_prefix(key) {
            out.push(v.trim());
        }
    }
    out
}

pub fn unquote(v: &str) -> String {
    let body = v
        .strip_prefix('"')
        .and_then(|q| q.strip_suffix('"'))
        .unwrap_or(v);
    unescape_python_like(body)
}

/// The marker that ends the line a `// expect: CODE` diagnostic or trap
/// points at (decision 506): the case says where, so no line count can drift
/// when a header line comes or goes.
pub const HERE: &str = "// <- here";

/// The 1-based file lines that end with the `// <- here` marker.
pub fn marked_lines(text: &str) -> Vec<usize> {
    text.split('\n')
        .enumerate()
        .filter(|(_, l)| l.trim_end().ends_with(HERE))
        .map(|(i, _)| i + 1)
        .collect()
}

/// Parses `// expect: ...`. A diagnostic or trap's line is the file line
/// marked `// <- here`.
pub fn parse_header(text: &str) -> Result<Expect, String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let head = lines.first().copied().unwrap_or("").trim();
    let bad = || format!("first line is not `// expect: ...`: {head}");
    let Some(after_slashes) = head.strip_prefix("//") else {
        return Err(bad());
    };
    let Some(spec) = after_slashes.trim_start().strip_prefix("expect:") else {
        return Err(bad());
    };
    let spec = spec.trim();
    let marks = marked_lines(text);
    let unmarked = |e: Expect| {
        if marks.is_empty() {
            Ok(e)
        } else {
            Err(format!(
                "line {} ends with `{HERE}`, but `// expect: {spec}` names no diagnostic to point at",
                marks[0]
            ))
        }
    };

    if let Some(n) = spec.strip_prefix("exit ") {
        if let Ok(code) = n.trim().parse::<i32>() {
            return unmarked(Expect::Exit(code));
        }
    }
    if spec == "ok" {
        return unmarked(Expect::Ok);
    }
    if let Some(rest) = spec.strip_prefix("ok,") {
        let rest = rest.trim();
        if let Some(rest) = rest.strip_prefix("output") {
            let rest = rest.trim();
            if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                return unmarked(Expect::OkOutput(unescape_python_like(inner)));
            }
        }
        return Err(bad());
    }

    // `E0601` or `R0301 (checked)`, with the line marked `// <- here`.
    let parts: Vec<&str> = spec.split_whitespace().collect();
    if parts.get(1) == Some(&"at") {
        return Err(format!(
            "`// expect: {spec}`: `at N` is gone (decision 506); write `// expect: {}` and end the line it points at with `{HERE}`",
            parts[0]
        ));
    }
    let tag_ok = |t: &str| {
        t.len() > 2
            && t.starts_with('(')
            && t.ends_with(')')
            && t[1..t.len() - 1]
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_')
    };
    let Some(&code) = parts.first() else {
        return Err(bad());
    };
    if !is_diag_code(code) || parts.len() > 2 || (parts.len() == 2 && !tag_ok(parts[1])) {
        return Err(bad());
    }
    let in_files = marked_in_files(text);
    let (module, line) = match (marks.as_slice(), in_files.as_slice()) {
        ([line], []) => ("program".to_string(), *line),
        ([], [(m, line)]) if !code.starts_with('R') => (m.clone(), *line),
        ([], []) => {
            return Err(format!(
                "`// expect: {spec}` needs the line it points at to end with `{HERE}`"
            ))
        }
        (more, files) => {
            return Err(format!(
                "`{HERE}` marks lines {more:?} and {files:?} of `// file:` bodies; mark only the line `{code}` points at"
            ))
        }
    };
    let code = code.to_string();
    Ok(if code.starts_with('R') {
        Expect::Trap { code, line }
    } else {
        Expect::Diag { code, module, line }
    })
}

/// The `// <- here` lines of the `// file: PATH "TEXT"` bodies, each with the module its body is
/// (`kit/m.cp` is `kit.m`): a diagnostic a library module gets is marked in its own text.
fn marked_in_files(text: &str) -> Vec<(String, usize)> {
    (header_values(text, "file:").into_iter())
        .filter_map(|v| v.split_once(char::is_whitespace))
        .flat_map(|(rel, body)| {
            let module = rel.strip_suffix(".cp").unwrap_or(rel).replace('/', ".");
            let lines = marked_lines(&unquote(body.trim()));
            lines.into_iter().map(move |l| (module.clone(), l))
        })
        .collect()
}

/// `E0601`, or the name of a library's `@lint` (`square_by_hand`, R06.4.9).
fn is_diag_code(s: &str) -> bool {
    let bytes = s.as_bytes();
    let numbered = bytes.len() == 5
        && matches!(bytes[0], b'E' | b'L' | b'R' | b'W')
        && bytes[1..].iter().all(|b| b.is_ascii_digit());
    let named = bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes.contains(&b'_')
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_');
    numbered || named
}

fn unescape_python_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('0') => out.push('\0'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_parser_handles_all_expect_forms() {
        let exp = parse_header("// expect: ok\n// rule: R-01\nlet x = 1\n").unwrap();
        assert_eq!(exp, Expect::Ok);

        let exp = parse_header("// expect: ok, output \"hello\\n\"\nprint(\"hello\")\n").unwrap();
        assert_eq!(exp, Expect::OkOutput("hello\n".into()));

        let exp =
            parse_header("// expect: E0601\n// rule: 05.1\nlet a = 1\nf(a) // <- here\n").unwrap();
        assert_eq!(
            exp,
            Expect::Diag {
                code: "E0601".into(),
                module: "program".into(),
                line: 4,
            }
        );

        let exp =
            parse_header("// expect: R0301 (checked)\nlet a = [1]\nprint(a[3])   // <- here  \n")
                .unwrap();
        assert_eq!(
            exp,
            Expect::Trap {
                code: "R0301".into(),
                line: 3,
            }
        );

        let exp = parse_header("// expect: square_by_hand\nx * x // <- here\n").unwrap();
        assert_eq!(
            exp,
            Expect::Diag {
                code: "square_by_hand".into(),
                module: "program".into(),
                line: 2,
            }
        );

        let lib =
            "// expect: E0611\n// file: kit/m.cp \"var t = 0 // <- here\\n\"\nuse kit.m.{g}\n";
        let exp = parse_header(lib).unwrap();
        let module = "kit.m".into();
        assert_eq!(
            exp,
            Expect::Diag {
                code: "E0611".into(),
                module,
                line: 1
            }
        );

        assert!(parse_header("let x = 1\n").is_err());
    }

    #[test]
    fn header_parser_rejects_line_counts_and_stray_markers() {
        let why = parse_header("// expect: E0601 at 4\nlet a = 1\n").unwrap_err();
        assert!(why.contains("`at N` is gone"), "{why}");
        let why = parse_header("// expect: E0601\nlet a = 1\n").unwrap_err();
        assert!(why.contains("needs the line it points at"), "{why}");
        let why = parse_header("// expect: E0601\na // <- here\nb // <- here\n").unwrap_err();
        assert!(why.contains("mark only"), "{why}");
        let why = parse_header("// expect: ok\nlet a = 1 // <- here\n").unwrap_err();
        assert!(why.contains("names no diagnostic"), "{why}");
        assert!(parse_header("// expect: E0601 (bad tag!)\na // <- here\n").is_err());
    }
}
