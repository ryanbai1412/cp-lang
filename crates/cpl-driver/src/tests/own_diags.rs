//! What ownership's messages point at and suggest.

use super::Opened;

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
