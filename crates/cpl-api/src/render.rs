//! Text rendering for the command line.

use cpl_diag::{Diagnostic, LineIndex, Span};
use std::fmt::Write;

/// The report of a changed file under `fmt --check`.
pub fn would_reformat(path: &str) -> String {
    format!("{path}: would be reformatted\n")
}

/// Renders one diagnostic the way `cpl check` prints it:
///
/// ```text
/// error[E0301]: `deg` is indexed by V, but `e` is an E
///   --> d.cp:7:17
///   |
/// 7 | let x = deg[e]
///   |             ^
///   = help: index with a V
/// ```
pub fn render(diag: &Diagnostic, path: &str, lines: &LineIndex) -> String {
    let (text, mut out) = (lines.text(), String::new());
    let (line, col) = lines.line_col(diag.span.start);
    let _ = writeln!(
        out,
        "{}[{}]: {}",
        diag.severity.as_str(),
        diag.code.0,
        diag.message
    );
    let _ = writeln!(out, "  --> {}:{}:{}", path, line + 1, col + 1);

    let mut marks: Vec<(Span, char, &str)> = vec![(diag.span, '^', "")];
    for label in &diag.labels {
        marks.push((label.span, '-', &label.message));
    }
    cpl_diag::sort_by_key(&mut marks, |m| m.0.start as u64);

    let width = marks
        .iter()
        .map(|m| (lines.line_of(m.0.start) + 1).to_string().len())
        .max()
        .unwrap_or(1);
    let _ = writeln!(out, "{:width$} |", "");
    let mut shown = None;
    for (span, mark, message) in marks {
        let line = lines.line_of(span.start);
        let (start, end) = lines.line_range(line).unwrap_or((0, 0));
        let src = &text[start as usize..end as usize];
        // Marks on one line share it: the source is printed once.
        if shown.replace(line) != Some(line) {
            let _ = writeln!(out, "{:>width$} | {}", line + 1, src);
        }
        // Columns are counted in characters so the caret lines up under
        // non-ASCII source.
        let from = span.start.clamp(start, end);
        let to = span.end.clamp(from, end);
        let pad = text[start as usize..from as usize].chars().count();
        let len = text[from as usize..to as usize].chars().count().max(1);
        // The pad is written out, not a format width: a width past `u16::MAX` panics.
        let _ = write!(
            out,
            "{:width$} | {}{}",
            "",
            " ".repeat(pad),
            mark.to_string().repeat(len)
        );
        if message.is_empty() {
            out.push('\n');
        } else {
            let _ = writeln!(out, " {message}");
        }
    }
    for note in &diag.notes {
        let _ = writeln!(out, "{:width$} = note: {note}", "");
    }
    if let Some(help) = diag.help_line() {
        let _ = writeln!(out, "{:width$} = help: {help}", "");
    }
    out
}

/// Renders every diagnostic, separated by blank lines, with a summary line.
pub fn render_all(diags: &[Diagnostic], path: &str, text: &str) -> String {
    let lines = LineIndex::new(text);
    let mut out = String::new();
    for diag in diags {
        out.push_str(&render(diag, path, &lines));
        out.push('\n');
    }
    let errors = diags
        .iter()
        .filter(|d| d.severity == crate::Severity::Error)
        .count();
    let warnings = diags
        .iter()
        .filter(|d| d.severity == crate::Severity::Warning)
        .count();
    let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    match (errors, warnings) {
        (0, 0) => {}
        (e, 0) => {
            let _ = writeln!(out, "{path}: {}", plural(e, "error"));
        }
        (0, w) => {
            let _ = writeln!(out, "{path}: {}", plural(w, "warning"));
        }
        (e, w) => {
            let _ = writeln!(
                out,
                "{path}: {}, {}",
                plural(e, "error"),
                plural(w, "warning")
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_diag::codes;

    #[test]
    fn a_caret_past_column_65535_is_shown_under_it() {
        let far = 100_000;
        let text = format!("let x = {}1\n", " ".repeat(far));
        let at = text.find('1').unwrap() as u32;
        let diag = Diagnostic::error(codes::WRONG_DOMAIN, Span::new(at, at + 1), "far");
        let out = render(&diag, "d.cp", &LineIndex::new(text.as_str()));
        let caret = out
            .lines()
            .find(|l| l.ends_with('^'))
            .expect("a caret line");
        assert_eq!(caret, format!("  | {}^", " ".repeat(at as usize)));
    }

    #[test]
    fn renders_code_location_caret_and_help() {
        let text = "let deg = 1\nlet x = deg[e]\n";
        let at = text.find("[e]").unwrap() as u32 + 1;
        let diag = Diagnostic::error(
            codes::WRONG_DOMAIN,
            Span::new(at, at + 1),
            "`deg` is indexed by V, but `e` is an E",
        )
        .with_help("index with a V");
        let out = render(&diag, "d.cp", &LineIndex::new(text));
        assert_eq!(
            out,
            "error[E0301]: `deg` is indexed by V, but `e` is an E\n  --> d.cp:2:13\n  |\n2 | let x = deg[e]\n  |             ^\n  = help: index with a V\n"
        );
    }

    #[test]
    fn labels_are_shown_in_source_order_with_their_text() {
        let text = "let n = 1\nn = 2\n";
        let diag = Diagnostic::error(
            codes::ASSIGN_TO_LET,
            Span::new(10, 11),
            "`n` is a `let`, so it can't be assigned",
        )
        .with_label(Span::new(4, 5), "declared here");
        let out = render(&diag, "a.cp", &LineIndex::new(text));
        assert!(
            out.contains("1 | let n = 1\n  |     - declared here\n2 | n = 2\n  | ^\n"),
            "{out}"
        );
    }

    #[test]
    fn marks_on_one_line_show_the_line_once() {
        let text = "f(mut x, mut x)\n";
        let diag = Diagnostic::error(codes::LENT_TWICE, Span::new(13, 14), "lent twice")
            .with_label(Span::new(6, 7), "also lent here");
        let out = render(&diag, "a.cp", &LineIndex::new(text));
        assert!(
            out.contains("1 | f(mut x, mut x)\n  |       - also lent here\n  |              ^\n"),
            "{out}"
        );
    }

    #[test]
    fn an_empty_span_at_end_of_line_still_gets_a_caret() {
        let text = "let x =\n";
        let diag = Diagnostic::error(
            codes::EXPECTED_EXPR,
            Span::point(7),
            "expected a value after `=`",
        );
        let out = render(&diag, "a.cp", &LineIndex::new(text));
        assert!(out.contains("1 | let x =\n  |        ^\n"), "{out}");
    }

    #[test]
    fn summary_counts_errors_and_warnings() {
        let text = "x\n";
        let diags = vec![
            Diagnostic::error(codes::UNRESOLVED_NAME, Span::new(0, 1), "a"),
            Diagnostic::warning(codes::TYPE_MISMATCH, Span::new(0, 1), "b"),
        ];
        assert!(render_all(&diags, "a.cp", text).ends_with("a.cp: 1 error, 1 warning\n"));
        assert_eq!(render_all(&[], "a.cp", text), "");
    }

    /// A lone `\r` ends a line for `cpl check`'s text as it does for the editor (audit S4).
    #[test]
    fn a_lone_cr_ends_a_line() {
        for src in ["let x = 1\rfoo\r", "let x = 1\r\nfoo\r\n"] {
            let at = src.find("foo").unwrap() as u32;
            let d = Diagnostic::error(cpl_diag::Code("E0201"), Span::new(at, at + 3), "no `foo`");
            let text = render_all(&[d], "a.cp", src);
            assert!(text.contains("a.cp:2:1"), "{src:?}: {text}");
            assert!(text.contains("2 | foo\n"), "{src:?}: {text}");
        }
    }

    /// The notes and help an editor shows are what `cpl check` writes under the caret (lsp.md 6).
    #[test]
    fn the_caret_says_what_the_editor_message_does() {
        let src = "let x = 1\nfoo\n";
        let d = Diagnostic::error(cpl_diag::Code("E0201"), Span::new(10, 13), "no `foo`")
            .with_note("n1")
            .with_fix("change to `x`", Span::new(10, 13), "x");
        let printed = render_all(std::slice::from_ref(&d), "a.cp", src);
        for line in d.lsp_message().lines().skip(1) {
            assert!(
                printed.contains(&format!("= {line}")),
                "{line:?} not in\n{printed}"
            );
        }
    }

    #[test]
    fn the_gutter_fits_the_line_number_and_the_summary_counts_each_severity() {
        let src = "a\n".repeat(9) + "boom\n";
        let at = src.find("boom").unwrap() as u32;
        let err = Diagnostic::error(cpl_diag::Code("E0201"), Span::new(at, at + 4), "bad");
        let warn = Diagnostic::warning(cpl_diag::Code("L0306"), Span::new(0, 1), "odd");
        let out = render_all(std::slice::from_ref(&err), "f.cp", &src);
        assert!(out.lines().any(|l| l == "   |"), "{out}");
        assert!(out.contains("10 | boom"), "{out}");
        assert!(out.ends_with("f.cp: 1 error\n"), "{out}");
        let out = render_all(&[err.clone(), err.clone(), warn.clone()], "f.cp", &src);
        assert!(
            out.contains("2 errors") && out.contains("1 warning"),
            "{out}"
        );
        let out = render_all(&[warn], "f.cp", &src);
        assert!(out.contains("1 warning") && !out.contains("error"), "{out}");
    }
}
