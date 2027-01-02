//! Value branches and recovery where an operator expects a tighter operand.
use super::*;

impl Parser<'_> {
    pub(super) fn if_value(&mut self) -> bool {
        self.if_clauses(NodeKind::IfExpr, |p| {
            if p.want(T::Colon, "`:` and the value") {
                p.value_body();
            }
        })
    }

    /// Parse the branches at normal `if` precedence, not the operator's.
    /// Only offer an edit for a complete choice on one line.
    pub(super) fn if_operand(&mut self) {
        let keyword = self.span();
        let mark = self.diagnostics.len();
        self.diagnostics
            .push(msgs::syntax::IF_OPERAND.error(keyword, &[]));
        let complete = self.if_value() && self.diagnostics.len() == mark + 1;
        if !complete || !CLOSERS.contains(&self.peek()) {
            return;
        }
        let end = self.written_end(keyword.end);
        let choice = Span::new(keyword.start, end).text(self.src);
        if !choice.contains(['\n', '\r']) {
            self.diagnostics[mark].fixes.push(cpl_diag::Fix::write(
                &format!("({choice})"),
                None,
                vec![
                    (Span::point(keyword.start), "(".into()),
                    (Span::point(end), ")".into()),
                ],
            ));
        }
    }
}

#[test]
fn an_if_operand_wraps_just_the_complete_choice() {
    for (before, choice, after) in [
        ("print(a + ", "if a < b: -b else: b", ")"),
        ("State(x + ", "if ok: 1 else: 0", ", active, done)"),
        (
            "n * ",
            "if ok: f(a, b) elif ready: 2 else: v[i] + 1",
            "  // next",
        ),
        ("-", "if ok: (if c: a else: b) else: x", ""),
        ("a == ", "if ok: \"yes\" else: \"no\"", " // λ"),
    ] {
        let src = format!("{before}{choice}{after}");
        let file = parse_expr(&src);
        assert_eq!(file.root.text(), src);
        assert_eq!(file.diagnostics.len(), 1, "{src}: {:?}", file.diagnostics);
        let d = &file.diagnostics[0];
        assert_eq!(d.code, codes::EXPECTED_EXPR);
        assert_eq!(d.span.start as usize, before.len());
        let (fixed, applied) = cpl_diag::splice_fixes(&src, &file.diagnostics);
        assert_eq!(applied, 1, "{src}");
        assert_eq!(fixed, format!("{before}({choice}){after}"));
        assert!(parse_expr(&fixed).diagnostics.is_empty(), "{fixed}");
    }
}

#[test]
fn an_if_operand_needs_a_complete_branch_before_offering_an_edit() {
    for src in [
        "a + if ok: 1",
        "a + if ok: (if inner: 1 else: 2)",
        "a + if ok: 1 else:",
        "a + if ok: 1\n    else: 2",
        "f(a + if ok: 1 else: 2 extra, b)",
    ] {
        let file = parse_expr(src);
        assert!(!file.diagnostics.is_empty(), "{src}");
        assert!(file.diagnostics.iter().all(|d| d.fixes.is_empty()), "{src}");
    }
}

#[test]
fn the_next_argument_keeps_its_own_error() {
    let src = "f(a + if ok: 1 else: 0, b +)";
    let file = parse_expr(src);
    assert_eq!(file.diagnostics.len(), 2, "{:?}", file.diagnostics);
    let (fixed, _) = cpl_diag::splice_fixes(src, &file.diagnostics);
    assert_eq!(fixed, "f(a + (if ok: 1 else: 0), b +)");
    assert_eq!(parse_expr(&fixed).diagnostics.len(), 1);
}
