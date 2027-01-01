//! A statement ends its line: what it leaves there is damage, not another statement.
use super::tests::stmts;
use crate::ast::{self, AstNode};

#[test]
fn what_a_compound_statement_leaves_on_its_line_is_one_error() {
    // After a one-line body or a broken header, the rest of the line is damage: one `Error`,
    // never another statement starting mid-line with a `MissingExpr`.
    for src in [
        "if c: xs.,push(1)\nv = 4\n",
        "if b.() == []: return true\nv = 4\n",
    ] {
        let (got, _) = stmts(src);
        let kinds: Vec<&str> = got.iter().map(|s| s.split('(').next().unwrap()).collect();
        assert_eq!(
            kinds,
            ["IfStmt", "Error", "AssignStmt"],
            "{src:?}: {got:#?}"
        );
    }
    let (got, errors) = stmts("if c: x = 1 else: x = 2\nv = 4\n");
    assert_eq!(errors, 0, "{got:#?}");
    assert_eq!(got.len(), 2, "{got:#?}");
}

/// `= v` with nothing before the `=` writes no place: the parser's `Missing` there is no target,
/// so no hole sits where none was typed (`a.=a`, the `.` of `..=` deleted, once read `=a` so
/// and the editor found two facts at one spot).
#[test]
fn an_assignment_with_no_place_has_no_target() {
    let src = "fn f(a: Int):\n    =a\n";
    let file = crate::parse(src);
    let a = (file.root.descendants())
        .find_map(ast::AssignStmt::cast)
        .expect("an assignment");
    assert!(a.target().is_none(), "{:?}", a.target());
    assert_eq!(a.value().unwrap().syntax().text().to_string().trim(), "a");
}

#[test]
fn a_run_of_unindented_headers_keeps_its_body_and_reports_once() {
    let src = "for x in a:\nif x > 10:\nprint(x)\nprint(0)\n";
    let (nodes, errors) = stmts(src);
    assert_eq!(errors, 1);
    assert_eq!(nodes.len(), 2);
    assert!(nodes[0].contains("IfStmt"));
    assert!(nodes[0].contains("ExprStmt"));
}

#[test]
fn else_if_fix_replaces_both_words_and_keeps_the_condition() {
    let src = "if a: f()\nelse  if b: g()\nelse: h()\n";
    let file = crate::parse(src);
    assert_eq!(file.root.text(), src);
    assert_eq!(file.diagnostics.len(), 1);
    let (span, text) = &file.diagnostics[0].fixes[0].edits[0];
    let mut fixed = src.to_owned();
    fixed.replace_range(span.start as usize..span.end as usize, text);
    assert_eq!(fixed, "if a: f()\nelif b: g()\nelse: h()\n");
    assert!(crate::parse(&fixed).diagnostics.is_empty());
}
