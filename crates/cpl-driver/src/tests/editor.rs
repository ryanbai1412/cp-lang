//! The fixes a diagnostic offers, and the IR dumps.

use super::*;

#[test]
fn assigning_a_let_offers_var() {
    let src = "let total = 1\nfn bump() -> Int:\n    total = 2\n    total\nprint(bump())\n";
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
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

/// `let ` before a name first set in a block declares it there; before an arm's body it would
/// not parse, so that assignment is told it is undeclared with no fix.
#[test]
fn a_name_assigned_before_it_is_declared_offers_let_only_where_let_parses() {
    let let_fixes = |src: &str| -> Vec<(String, Vec<(String, String)>)> {
        let s = Opened::new(src);
        let diags = s.program().err().expect("refused");
        (diags.iter())
            .filter(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::UNRESOLVED_NAME))
            .flat_map(|d| &d.fixes)
            .map(|f| {
                let edits = (f.edits.iter())
                    .map(|(span, new)| (src[..span.start as usize].lines().count().to_string(), new.clone()))
                    .collect();
                (f.title.clone(), edits)
            })
            .collect()
    };
    let in_block = "fn f() -> Int:\n    total = 2\n    total\nprint(f())\n";
    let want = vec![(
        "declare `total` with `let`".to_string(),
        vec![("2".to_string(), "let ".to_string())],
    )];
    assert_eq!(let_fixes(in_block), want);
    let in_arm =
        "fn f(k: Int):\n    match k:\n        0 => total = 1\n        _ => print(k)\nf(0)\n";
    assert_eq!(let_fixes(in_arm), []);
    let s = Opened::new(in_arm);
    let diags = s.program().err().expect("refused");
    assert!(
        diags.iter().any(|d| d
            .to_string()
            .contains("`total` is assigned before it is declared")),
        "{diags:?}"
    );
}

#[test]
fn a_getter_called_with_parens_offers_it_bare() {
    let src = "let xs = [1, 2]\nprint(xs.len( ))\n";
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
    assert_eq!(diags.len(), 1, "{diags:?}");
    let d = &diags[0];
    assert!(d.to_string().contains("`len` is a getter"), "{d}");
    let fix = d.fixes.first().expect("a fix");
    assert_eq!(fix.title, "write `xs.len`");
    let edits: Vec<_> = (fix.edits.iter())
        .map(|(span, new)| (&src[span.start as usize..span.end as usize], new.as_str()))
        .collect();
    assert_eq!(edits, [("( )", "")]);
}

#[test]
fn a_question_in_a_condition_offers_none_as_false() {
    let src = "fn first(xs: List<Int>) -> ?Bool:\n    if xs.first()? > 0:\n        return true\n    false\nprint(first([1]))\n";
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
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
    let src = "// mo\nprint(mo_order(3))\n";
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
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
    let src = "let total = 1\nprint(totl)\n";
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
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
    let open = Opened::new;
    let s = open("fn twice(n: Int) -> Int = n * 2\nprint(twice(3))\n");
    let raw = s.built().ir(IrStage::Raw).unwrap();
    assert!(raw.contains("fn twice(n: Int) -> Int:\n"), "{raw}");
    assert!(raw.contains(" = twice(3)\n"), "{raw}");
    for stage in [IrStage::Owned, IrStage::Canonical, IrStage::Optimized] {
        let text = s.built().ir(stage).unwrap();
        assert!(
            text.contains("fn twice(n: Int) -> Int:\n"),
            "{stage:?}: {text}"
        );
    }
    assert_ne!(
        s.built().ir(IrStage::Raw).unwrap(),
        s.built().ir(IrStage::Owned).unwrap()
    );
    assert!(open("print(nope)\n").built().ir(IrStage::Owned).is_err());
    // Raw IR comes before ownership, so a program it rejects still shows its fns.
    let lent = open("fn f(xs: List<Int>) -> List<Int> = xs\nprint(f([1]))\n");
    assert!(lent.built().ir(IrStage::Owned).is_err());
    let raw = lent.built().ir(IrStage::Raw).unwrap();
    assert!(raw.contains("fn f(xs: List<Int>) -> List<Int>:\n"), "{raw}");
    assert_eq!(IrStage::named("optimized"), Some(IrStage::Optimized));
    assert_eq!(IrStage::named("opt"), None);
}

#[test]
fn a_lends_without_its_arrow_offers_to_insert_it() {
    let src = "domain V = 1..=4\nvar a: [V]Int = 0\nfn get(xs: [V]Int, l: V) lends Int = xs[l]\nprint(get(a, 1))\n";
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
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
