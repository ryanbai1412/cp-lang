//! What ownership's messages point at and suggest.

use super::{alone, program, Build, Checks, Opened, Roots};

/// Both calls pass through the same identity call in wrap. Only the second
/// callback writes the walked list, and editing wrap changes which one runs.
#[test]
fn returned_callbacks_use_each_callers_arguments_after_edits() {
    let src = "fn each_with(xs: List<Int>, f: Int -> ()):
    for x in xs:
        f(x)
fn identity(f: Int -> ()) -> (Int -> ()) = f
fn wrap(f: Int -> ()) -> (Int -> ()) = identity(f)
var a = [1, 2]
var b = [3, 4]
fn run():
    each_with(a, wrap(x => b.push(x)))
    each_with(a, wrap(x => a.push(x)))
run()
";
    let safe = src.replace("identity(f)", "identity(x => b.push(x))");
    let (db, root) = alone(src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let check = || crate::compile(&db, &root, false, &build, None);
    let conflict = || {
        let errors = check().err().expect("second callback conflicts");
        assert_eq!(errors.len(), 1, "{errors:?}");
        let error = &errors[0];
        assert!(
            matches!(error.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::USED_WHILE_LENT)
        );
        assert_eq!(error.at.as_ref().unwrap().line, 10);
    };
    conflict();
    program(&db, &safe, &Roots::std());
    check().expect("both callbacks write b");
    program(&db, src, &Roots::std());
    conflict();
}

#[test]
fn a_moved_move_closure_is_not_told_to_clone() {
    let src = "fn go() -> Int:\n    let xs = [4, 5]\n    let h = move (k: Int) => k + xs.len\n    let h2 = h\n    h(1) + h2(2)\nprint(go())\n";
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
    let d = (diags.iter())
        .find(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::USE_AFTER_MOVE))
        .expect("E0608");
    let help = d.help.as_deref().unwrap_or_default();
    assert!(!help.contains("clone"), "{d:?}");
    assert!(help.contains("`move`"), "{d:?}");
}

#[test]
fn a_struct_built_from_a_lent_field_points_at_it() {
    let src = "struct W<T>:\n    pub var buf: List<T>\n    pub var n: Int\n\nimpl<T> W<T>:\n    pub fn take(mut self) -> W<T>:\n        let out = W(buf, n)\n        buf = []\n        out\n\nvar q = W([1, 2], 2)\nprint(q.take().n)\n";
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
    let d = (diags.iter())
        .find(
            |d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::USED_WHILE_LENT),
        )
        .expect("E0602");
    let at: Vec<_> = (d.labels.iter())
        .map(|l| &src[l.span.start as usize..l.span.end as usize])
        .collect();
    assert_eq!(at, ["buf"], "{d:?}");
    assert!(
        d.help.as_deref().is_some_and(|h| h.contains("`.take()`")),
        "{d:?}"
    );
}

/// Ownership's errors come in declaration order, a fn's before its lambdas', in every fresh
/// database: each holds its own hash seeds, so an order a hash map leaked shows up across runs.
#[test]
fn ownership_errors_keep_declaration_order_in_every_build() {
    let src = "fn total(h: List<Int>) -> Int = h.len\n\nfn build(m: 1..=9) -> List<Int>:\n    fn attempt(seed: Int) -> List<Int>:\n        let h: List<List<Int>> = [[seed], [m]]\n        h.max(by: total)!\n    (0..3).map(attempt).max(by: total)!\n\nprint(build(5))\n";
    let own_lines = || -> Vec<u32> {
        let diags = Opened::new(src).program().err().expect("refused");
        (diags.iter())
            .filter(|d| d.stage == crate::Stage::Own)
            .filter_map(|d| d.at.as_ref().map(|at| at.line))
            .collect()
    };
    for _ in 0..16 {
        assert_eq!(own_lines(), [7, 6]);
    }
}
