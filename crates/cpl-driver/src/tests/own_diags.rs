//! What ownership's messages point at and suggest.

#[test]
fn a_moved_move_closure_is_not_told_to_clone() {
    use crate::facade::{Session, Snapshot};
    let src = "fn go() -> Int:\n    let xs = [4, 5]\n    let h = move (k: Int) => k + xs.len\n    let h2 = h\n    h(1) + h2(2)\nprint(go())\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::USE_AFTER_MOVE))
        .expect("E0608");
    let help = d.help.as_deref().unwrap_or_default();
    assert!(!help.contains("clone"), "{d:?}");
    assert!(help.contains("`move`"), "{d:?}");
}

#[test]
fn a_struct_built_from_a_lent_field_points_at_it() {
    use crate::facade::{Session, Snapshot};
    let src = "struct W<T>:\n    pub var buf: List<T>\n    pub var n: Int\n\nimpl<T> W<T>:\n    pub fn take(mut self) -> W<T>:\n        let out = W(buf, n)\n        buf = []\n        out\n\nvar q = W([1, 2], 2)\nprint(q.take().n)\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_base::build::Entry::Program)
        .err()
        .expect("refused");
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
