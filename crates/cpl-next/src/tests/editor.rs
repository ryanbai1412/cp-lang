//! What the editor reads: types at a place, completions, offers and dumps.

use super::*;

#[test]
fn slow_type_at_reads_the_typed_tree() {
    use crate::facade::{Session, Snapshot};
    let src = "fn twice(n: Int) -> Int:\n    n * 2\n\nlet b = 3 < 4\nlet c = twice(3)\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    assert!(s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .is_ok());
    let at = |text: &str| {
        s.type_at("program.cp", src.find(text).unwrap() as u32)
            .map(|t| t.text())
    };
    assert_eq!(at("n * 2").as_deref(), Some("Int"));
    assert_eq!(at("< 4").as_deref(), Some("Bool"));
    assert_eq!(at("twice(3)").as_deref(), Some("Int"));
    assert!(s.type_at("program.cp", src.len() as u32).is_none());
    let int = s
        .type_at("program.cp", src.find("twice(3)").unwrap() as u32)
        .unwrap();
    assert_eq!(
        (int.range(), int.decl(), int.args().len()),
        (Some((None, None)), None, 0)
    );
    let whole = cpl_diag::Span::new(0, src.len() as u32);
    let outermost: Vec<String> = (s.types_in("program.cp", whole).iter())
        .filter(|(span, _)| src[span.start as usize..].starts_with("3 < 4"))
        .map(|(_, t)| t.text())
        .collect();
    assert_eq!(outermost, ["Bool", "Int"]);
    let src = "struct P:\n    a: Int\nlet p = P(a: 1)\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let p = s
        .type_at("program.cp", src.find("P(a").unwrap() as u32)
        .unwrap();
    let decl = p.decl().unwrap();
    assert_eq!(
        (p.text(), decl.line, decl.head.as_str()),
        ("P".into(), 1, "struct P")
    );
    let members: Vec<String> = p.members().into_iter().map(|(n, _)| n).collect();
    assert!(
        members.contains(&"a".into()) && members.contains(&"eq".into()),
        "{members:?}"
    );
    assert!(p.implements("Eq") && !p.implements("NoSuchTrait"));
}

#[test]
fn complete_lists_the_scope_names_a_prefix_starts() {
    use crate::facade::{Session, Snapshot};
    let src =
        "fn twice(n: Int) -> Int:\n    n * 2\n\nfn triple(n: Int) -> Int:\n    n * 3\n\nlet c = twi";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let names = |at: usize| -> Vec<String> {
        s.complete("program.cp", at as u32)
            .iter()
            .map(|(n, _)| n.to_string())
            .collect()
    };
    assert_eq!(names(src.len()), ["twice"]);
    let t = names(src.len() - 2);
    assert!(
        t.contains(&"triple".into())
            && t.contains(&"twice".into())
            && t.iter().all(|n| n.starts_with('t'))
    );
    let print = s.complete("program.cp", src.find("fn twice").unwrap() as u32);
    assert!(print
        .iter()
        .any(|(n, i)| *n == "print" && i.module == "std.show"));
}

#[test]
fn assigning_a_let_offers_var() {
    use crate::facade::{Session, Snapshot};
    let src = "let total = 1\nfn bump() -> Int:\n    total = 2\n    total\nprint(bump())\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::ASSIGN_TO_LET))
        .expect("E0405");
    let fix = d.fixes.first().expect("a fix");
    assert_eq!(fix.title, "declare `total` with `var`");
    let edits: Vec<_> = (fix.edits.iter())
        .map(|(span, new)| (&src[span.start as usize..span.end as usize], new.as_str()))
        .collect();
    assert_eq!(edits, [("let", "var")]);
    assert_eq!(d.labels.len(), 1);
}

#[test]
fn a_question_in_a_condition_offers_none_as_false() {
    use crate::facade::{Session, Snapshot};
    let src = "fn first(xs: List<Int>) -> ?Bool:\n    if xs.first()? > 0:\n        return true\n    false\nprint(first([1]))\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::QUESTION_IN_CONDITION))
        .unwrap_or_else(|| panic!("{diags:?}"));
    let fix = d.fixes.first().expect("a fix");
    assert_eq!(fix.title, "treat `None` as false");
    let edits: Vec<_> = (fix.edits.iter())
        .map(|(span, new)| (&src[span.start as usize..span.end as usize], new.as_str()))
        .collect();
    assert_eq!(edits, [("xs.first()? > 0", "(xs.first()? > 0) ?? false")]);
}

#[test]
fn an_unknown_std_name_offers_its_use_line() {
    use crate::facade::{Session, Snapshot};
    let src = "// mo\nprint(mo_order(3))\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(
            |d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::UNRESOLVED_NAME),
        )
        .unwrap_or_else(|| panic!("{diags:?}"));
    let fix = d.fixes.first().expect("a fix");
    assert_eq!(fix.title, "add `use std.mo.{mo_order}`");
    let ((span, new), mut fixed) = (&fix.edits[0], src.to_string());
    fixed.replace_range(span.start as usize..span.end as usize, new);
    assert_eq!(fixed, "// mo\nuse std.mo.{mo_order}\nprint(mo_order(3))\n");
}

#[test]
fn an_unknown_name_offers_the_closest_in_scope() {
    use crate::facade::{Session, Snapshot};
    let src = "let total = 1\nprint(totl)\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(
            |d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::UNRESOLVED_NAME),
        )
        .unwrap_or_else(|| panic!("{diags:?}"));
    assert_eq!(d.help.as_deref(), Some("did you mean `total`?"), "{d:?}");
    let fix = d.fixes.first().expect("a fix");
    let edits: Vec<_> = (fix.edits.iter())
        .map(|(span, new)| (&src[span.start as usize..span.end as usize], new.as_str()))
        .collect();
    assert_eq!(
        (fix.title.as_str(), edits),
        ("change to `total`", vec![("totl", "total")])
    );
}

#[test]
fn slow_dump_ir_prints_each_stage_and_a_rejections_diagnostics() {
    let open = |src: &str| {
        facade::Session::open(
            facade::Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src),
        )
    };
    let s = open("fn twice(n: Int) -> Int = n * 2\nprint(twice(3))\n");
    let raw = s.ir("program.cp", IrStage::Raw).unwrap();
    assert!(raw.contains("fn twice(n: Int) -> Int:\n"), "{raw}");
    assert!(raw.contains(" = twice(3)\n"), "{raw}");
    for stage in [IrStage::Owned, IrStage::Canonical, IrStage::Optimized] {
        let text = s.ir("program.cp", stage).unwrap();
        assert!(
            text.contains("fn twice(n: Int) -> Int:\n"),
            "{stage:?}: {text}"
        );
    }
    assert_ne!(
        s.ir("program.cp", IrStage::Raw).unwrap(),
        s.ir("program.cp", IrStage::Owned).unwrap()
    );
    assert!(open("print(nope)\n")
        .ir("program.cp", IrStage::Owned)
        .is_err());
    // Raw IR comes before ownership, so a program it rejects still shows its fns.
    let lent = open("fn f(xs: List<Int>) -> List<Int> = xs\nprint(f([1]))\n");
    assert!(lent.ir("program.cp", IrStage::Owned).is_err());
    let raw = lent.ir("program.cp", IrStage::Raw).unwrap();
    assert!(raw.contains("fn f(xs: List<Int>) -> List<Int>:\n"), "{raw}");
    assert_eq!(IrStage::named("optimized"), Some(IrStage::Optimized));
    assert_eq!(IrStage::named("opt"), None);
}

#[test]
fn slow_dump_own_shows_what_each_binding_freezes_and_lends() {
    let open = |src: &str| {
        facade::Session::open(
            facade::Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src),
        )
    };
    let src = "fn f(n: Int) -> Int:\n    var xs = [n, 2]\n    let v = xs.rev\n    fn put(i: Int):\n        xs[i] = i\n    put(0)\n    xs.len\nprint(f(1))\n";
    let text = open(src).ir("program.cp", IrStage::Borrows).unwrap();
    // A view freezes and lends its source; a nested fn lends its captures but freezes none.
    assert!(text.contains(" v: frozen [xs] lent [xs]"), "{text}");
    assert!(text.contains(" put: frozen [] lent [xs]"), "{text}");
    // A file body's `let` is a global, shown where it is first written.
    let top = open("var xs = [1, 2]\nlet v = xs.rev\nprint(v.len)\n");
    let text = top.ir("program.cp", IrStage::Borrows).unwrap();
    assert!(text.contains(" v: frozen [xs] lent [xs]"), "{text}");
    assert!(open("print(nope)\n")
        .ir("program.cp", IrStage::Borrows)
        .is_err());
}

#[test]
fn a_lends_without_its_arrow_offers_to_insert_it() {
    use crate::facade::{Session, Snapshot};
    let src = "domain V = 1..=4\nvar a: [V]Int = 0\nfn get(xs: [V]Int, l: V) lends Int = xs[l]\nprint(get(a, 1))\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::REMOVED_SYNTAX))
        .unwrap_or_else(|| panic!("{diags:?}"));
    let fix = d.fixes.first().expect("a fix");
    let ((span, new), mut fixed) = (&fix.edits[0], src.to_string());
    fixed.replace_range(span.start as usize..span.end as usize, new);
    assert_eq!(fix.title, "write `-> lends`");
    assert!(
        fixed.contains("fn get(xs: [V]Int, l: V) -> lends Int = xs[l]"),
        "{fixed}"
    );
}
