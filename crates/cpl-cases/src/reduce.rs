//! `cargo xtask reduce FILE --has TEXT [--exit N] [--on interp|engine|cpp]`: the smallest
//! program, by lines, blocks and parenthesized expressions, that still makes its run say TEXT
//! (signals.md 6).
//!
//! The reduction is greedy and deterministic: it deletes halves, then quarters, down to single
//! lines and whole blocks (a line and every line indented under it), then unwraps blocks (drops
//! a `:` header and dedents its body), then replaces a parenthesized `(a op b)` by one operand
//! or drops its parentheses, and repeats until no step keeps the predicate. Every candidate it
//! keeps satisfied the predicate, so the result does too.

/// Leading spaces.
fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// One past the last line of the block line `i` opens: the lines after it indented deeper.
fn block_end(lines: &[String], i: usize) -> usize {
    let at = indent(&lines[i]);
    let mut j = i + 1;
    while j < lines.len() && (lines[j].trim().is_empty() || indent(&lines[j]) > at) {
        j += 1;
    }
    j
}

/// `lines` without `from..to`.
fn without(lines: &[String], from: usize, to: usize) -> Vec<String> {
    [&lines[..from], &lines[to..]].concat()
}

/// `lines` with block header `i` dropped and its body dedented to the header's indent.
fn unwrapped(lines: &[String], i: usize) -> Option<Vec<String>> {
    let end = block_end(lines, i);
    if !lines[i].trim_end().ends_with(':') || end == i + 1 {
        return None;
    }
    let by = indent(&lines[i + 1]).checked_sub(indent(&lines[i]))?;
    let body = lines[i + 1..end]
        .iter()
        .map(|l| l.get(by.min(indent(l))..).unwrap_or("").to_string());
    Some([&lines[..i], &body.collect::<Vec<_>>()[..], &lines[end..]].concat())
}

/// The binary operators an operand is split at, spaced as programs write them.
const OPS: [&str; 15] = [
    " or ", " and ", " == ", " != ", " <= ", " >= ", " < ", " > ", " + ", " - ", " * ", " / ",
    " % ", " << ", " >> ",
];

/// The index of the `)` matching the `(` at `open`.
fn closing(b: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (j, &c) in b.iter().enumerate().skip(open) {
        depth += i32::from(c == b'(') - i32::from(c == b')');
        if depth == 0 {
            return Some(j);
        }
    }
    None
}

/// `inner`'s operands at its outermost binary operator, or `None` when it has none or a
/// top-level comma (a tuple).
fn operands(inner: &str) -> Option<Vec<&str>> {
    let b = inner.as_bytes();
    let (mut depth, mut cuts) = (0, Vec::new());
    let mut j = 0;
    while j < b.len() {
        match b[j] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b',' if depth == 0 => return None,
            b'"' => j += inner[j + 1..].find('"').map_or(b.len(), |k| k + 1),
            _ => {}
        }
        if depth == 0 {
            if let Some(op) = OPS.iter().find(|op| inner[j..].starts_with(**op)) {
                cuts.push((j, op.len()));
                j += op.len();
                continue;
            }
        }
        j += 1;
    }
    let mut out = Vec::new();
    let mut from = 0;
    for (at, len) in cuts {
        out.push(&inner[from..at]);
        from = at + len;
    }
    out.push(&inner[from..]);
    (out.len() > 1).then_some(out)
}

/// `line` with one parenthesized expression made smaller: replaced by one of its operands, or
/// without its parentheses. A call's parentheses stay around the operand it keeps; a tuple's
/// are left alone.
fn smaller_exprs(line: &str) -> Vec<String> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    for (i, _) in line.match_indices('(') {
        let call = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b"_])".contains(&b[i - 1]));
        let Some(j) = closing(b, i) else {
            continue;
        };
        let inner = &line[i + 1..j];
        let Some(parts) = operands(inner) else {
            continue;
        };
        let (keep, after) = if call { (i + 1, j) } else { (i, j + 1) };
        let spliced = |by: &str| format!("{}{by}{}", &line[..keep], &line[after..]);
        for p in parts {
            let p = p.trim();
            let grouped = p.starts_with('(') && closing(p.as_bytes(), 0) == Some(p.len() - 1);
            let bare = call || grouped || !p.contains(' ');
            out.push(spliced(&if bare {
                p.to_string()
            } else {
                format!("({p})")
            }));
        }
        if !call {
            out.push(spliced(inner));
        }
    }
    out
}

fn joined(lines: &[String]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

/// What a reduction found: the program, and how many candidates it tried.
pub struct Reduced {
    pub text: String,
    pub tests: usize,
}

/// The smallest `text` this finds that `keep` still holds for; `None` when `keep` doesn't hold
/// for `text` itself.
pub fn reduce(text: &str, keep: &mut dyn FnMut(&str) -> bool) -> Option<Reduced> {
    let mut tests = 1;
    if !keep(text) {
        return None;
    }
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut try_ = |cand: Vec<String>, lines: &mut Vec<String>, tests: &mut usize| {
        *tests += 1;
        let ok = keep(&joined(&cand));
        if ok {
            *lines = cand;
        }
        ok
    };
    loop {
        let before = lines.len();
        let mut size = (lines.len() / 2).max(1);
        while size > 1 {
            let mut from = 0;
            while from < lines.len() {
                let to = (from + size).min(lines.len());
                if !try_(without(&lines, from, to), &mut lines, &mut tests) {
                    from = to;
                }
            }
            size /= 2;
        }
        let mut i = 0;
        while i < lines.len() {
            let end = block_end(&lines, i);
            if !try_(without(&lines, i, end), &mut lines, &mut tests)
                && !unwrapped(&lines, i).is_some_and(|c| try_(c, &mut lines, &mut tests))
            {
                i += 1;
            }
        }
        let mut changed = false;
        for i in 0..lines.len() {
            while smaller_exprs(&lines[i]).into_iter().any(|c| {
                let mut cand = lines.clone();
                cand[i] = c;
                try_(cand, &mut lines, &mut tests)
            }) {
                changed = true;
            }
        }
        if lines.len() == before && !changed {
            return Some(Reduced {
                text: joined(&lines),
                tests,
            });
        }
    }
}

/// The diagnostic codes (`E0606`) a run printed. A candidate that prints a code its original
/// didn't has a new error, so it shows a different bug, and the reducer refuses it.
pub fn codes(out: &str) -> std::collections::BTreeSet<&str> {
    let is_code =
        |w: &&str| w.len() == 5 && w.starts_with('E') && w[1..].bytes().all(|b| b.is_ascii_digit());
    out.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(is_code)
        .collect()
}

/// JSON lines: `id`, then a `cpl-reduce/1` naming the reduced program `out` (or none when `from`'s
/// own run fails the predicate), then `cpl-end/1`.
pub fn report(id: &str, from: &str, was: &str, got: Option<(&Reduced, &str)>) -> Vec<String> {
    use crate::triage::quote;
    let Some((r, out)) = got else {
        let why = quote(&format!("{from}'s own run doesn't satisfy the predicate"));
        let end =
            format!("{{\"schema\":\"cpl-end/1\",\"records\":0,\"kept\":false,\"why\":{why}}}");
        return vec![id.to_string(), end];
    };
    let row = format!(
        "{{\"schema\":\"cpl-reduce/1\",\"from\":{},\"out\":{},\"lines\":{},\"was\":{},\"tests\":{},\"next\":{}}}",
        quote(from),
        quote(out),
        r.text.lines().count(),
        was.lines().count(),
        r.tests,
        quote(&format!("cargo xtask run {out}"))
    );
    let end = "{\"schema\":\"cpl-end/1\",\"records\":1,\"kept\":true}".to_string();
    vec![id.to_string(), row, end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_result_keeps_its_predicate_and_drops_the_rest() {
        let text = "let a = 1\nif a > 0:\n    let b = 2\n    while b > 0:\n        boom(b)\n    print(b)\nprint(a)\n";
        let mut keep = |t: &str| t.contains("boom(b)") && t.contains("let b");
        let r = reduce(text, &mut keep).unwrap();
        assert_eq!(r.text, "let b = 2\nboom(b)\n");
        assert!(keep(&r.text) && r.tests > 1);
    }

    #[test]
    fn a_block_goes_whole_and_a_predicate_that_fails_at_first_gives_none() {
        let text = "x\nif c:\n    y\n    z\nw\n";
        // Indentation under `if c:` matters to this predicate, so the block can't be unwrapped.
        let mut keep = |t: &str| t.contains("    z") && t.contains("if c:");
        assert_eq!(reduce(text, &mut keep).unwrap().text, "if c:\n    z\n");
        assert!(reduce(text, &mut |t: &str| t.contains("nowhere")).is_none());
    }

    #[test]
    fn the_report_names_the_reduced_file_and_ends_with_its_count() {
        let r = Reduced {
            text: "a\n".into(),
            tests: 9,
        };
        let out = report("ID", "f.cp", "a\nb\nc\n", Some((&r, "o.cp")));
        assert_eq!(out[1], "{\"schema\":\"cpl-reduce/1\",\"from\":\"f.cp\",\"out\":\"o.cp\",\"lines\":1,\"was\":3,\"tests\":9,\"next\":\"cargo xtask run o.cp\"}");
        assert!(report("ID", "f.cp", "", None)[1].contains("\"kept\":false"));
    }

    #[test]
    fn an_expression_shrinks_to_the_operand_that_keeps_the_predicate() {
        let text = "print(yes(((6 < -6) and (v5 <= -6)) or l7.any(p8 => (p8 >= p8))))\n";
        let mut keep = |t: &str| t.contains("l7.any(") && t.contains("print(");
        let r = reduce(text, &mut keep).unwrap();
        assert_eq!(r.text, "print(yes(l7.any(p8 => p8)))\n");
        assert_eq!(smaller_exprs("f(a + b, c)"), Vec::<String>::new());
        assert_eq!(smaller_exprs("(1, 2 + 3)"), Vec::<String>::new());
        assert_eq!(smaller_exprs("x = (a + (b * c))")[1], "x = (b * c)");
    }

    #[test]
    fn codes_are_the_diagnostic_codes_a_run_printed() {
        let out = "check: p:1:2: E0606: `_` no (R08.1.5)\nE0101 again; E12 E01234 XE0101";
        assert_eq!(
            codes(out).into_iter().collect::<Vec<_>>(),
            ["E0101", "E0606"]
        );
    }
}
