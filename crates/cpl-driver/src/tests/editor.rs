//! The fixes a diagnostic offers, and the IR dumps.

use super::*;

#[test]
fn swapped_arguments_have_one_reversible_fix() {
    let decl = "fn pick(k: Int, n: Int, flag: Bool) -> Int = if flag: n else: k\nlet x = 2\n";
    for (wrong, right) in [
        ("pick(0, true, x)", "pick(0, x, true)"),
        ("pick(0, false,\n    12)", "pick(0, 12,\n    false)"),
    ] {
        let mut src = format!("{decl}print({wrong})\n");
        let ds = Opened::new(&src).program().err().expect("refused");
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(ds[0].code(), Some(cpl_diag::codes::TYPE_MISMATCH.0));
        assert_eq!(ds[0].labels.len(), 1);
        let [fix] = &ds[0].fixes[..] else {
            panic!("{ds:?}")
        };
        for (span, text) in fix.edits.iter().rev() {
            src.replace_range(span.start as usize..span.end as usize, text);
        }
        assert_eq!(src, format!("{decl}print({right})\n"));
        assert!(Opened::new(&src).program().is_ok());
    }
}

#[test]
fn mismatches_are_not_enough_to_guess_a_swap() {
    let decl = "fn pick(n: Int, flag: Bool) -> Int = if flag: n else: 0\n";
    for args in [
        "true, 'a'",
        "n: true, flag: 1",
        "not false, 1",
        "true, 1 + 2",
    ] {
        let src = format!("{decl}print(pick({args}))\n");
        let ds = Opened::new(&src).program().err().expect("refused");
        assert_eq!(ds.len(), 2, "{src}: {ds:?}");
        assert!(ds.iter().all(|d| d.fixes.is_empty()), "{src}: {ds:?}");
    }
}

#[test]
fn a_body_only_domain_use_offers_a_bound_that_checks() {
    for (src, expected) in [
        ("fn size<D>(d: D) -> Int = D.count", "D: Domain"),
        ("fn pos<D>(d: D) -> ?D = D.at(1)", "D: Ordered"),
        (
            "fn step<D: Domain>(d: D) -> ?D = d.next",
            "D: Ordered + Domain",
        ),
    ] {
        let src = format!("domain V = 0..2\n{src}\nprint(1)\n");
        let errors = Opened::new(&src).program().err().expect("missing bound");
        let edit = errors
            .iter()
            .flat_map(|d| &d.fixes)
            .find(|fix| fix.title.starts_with("bound "))
            .unwrap_or_else(|| panic!("{src}: {errors:?}"));
        let [(at, new)] = edit.edits.as_slice() else {
            panic!("{edit:?}")
        };
        let mut fixed = src.clone();
        fixed.replace_range(at.start as usize..at.end as usize, new);
        assert!(fixed.contains(expected), "{fixed}");
        if let Err(ds) = Opened::new(&fixed).program() {
            panic!("{fixed}: {ds:?}");
        }
    }
}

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

/// The first error of `src` with its fixes, each as its title and `src` after its edits.
fn mended(src: &str) -> (String, Vec<(String, String)>) {
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
    let d = &diags[0];
    let fixes = (d.fixes.iter()).map(|f| {
        let mut edits = f.edits.clone();
        edits.sort_by_key(|(at, _)| std::cmp::Reverse(at.start));
        let mut out = src.to_string();
        for (at, new) in edits {
            out.replace_range(at.start as usize..at.end as usize, &new);
        }
        (f.title.clone(), out)
    });
    (d.to_string(), fixes.collect())
}

#[test]
fn an_optional_where_its_value_is_needed_offers_a_default_and_a_bang() {
    // An `Int` gets the contest's -1; any other type has no default to guess.
    let (said, fixes) = mended("let xs = [3, 1]\nprint(\"best\", xs.max())\n");
    let text = "`xs.max()` may be None: it is a `?Int`, and `print` needs the `Int` inside";
    assert!(said.contains(text), "{said}");
    let titles: Vec<&str> = fixes.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(
        titles,
        [
            "write `xs.max() ?? -1`: -1 when it is None",
            "write `xs.max()!`: it is never None, and traps if it is"
        ]
    );
    assert!(
        fixes[0].1.contains("print(\"best\", xs.max() ?? -1)"),
        "{fixes:?}"
    );
    assert!(
        fixes[1].1.contains("print(\"best\", xs.max()!)"),
        "{fixes:?}"
    );
    let (_, fixes) = mended("let ws = [\"a\"]\nprint(ws.max())\n");
    assert_eq!(fixes.len(), 1, "{fixes:?}");
    assert!(fixes[0].1.contains("print(ws.max()!)"), "{fixes:?}");
    // Each fix leaves a program that checks.
    for src in fixes.iter().map(|f| &f.1) {
        assert!(Opened::new(src).program().is_ok(), "{src}");
    }
    // Two optionals, or one inside a list, are not one argument's to settle: no edit is guessed.
    for src in [
        "let m = [3].max()\nprint(m, m)\n",
        "let xs: List<?Int> = [None]\nprint(xs)\n",
    ] {
        let (said, fixes) = mended(src);
        assert!(
            said.contains("`?Int` may be None, and `Show` needs the `Int` inside"),
            "{said}"
        );
        assert!(said.contains("`x ?? d` is `d` when `x` is None"), "{said}");
        assert!(fixes.is_empty(), "{fixes:?}");
    }
}

#[test]
fn an_optional_where_a_plain_value_is_wanted_is_said_as_maybe_none() {
    let head = "let xs = [3, 1]\nlet ys = [1, 2, 3, 4]\nfn f(a: Int) -> Int: a\n";
    let needed = "is a `?Int`, and here the `Int` inside is needed";
    let order = "is a `?Int`, and `>` cannot order None";
    // A slot's type, an index, an argument, and either side of an ordering.
    for (line, x, why) in [
        (
            "let i: Int = xs.first_ge(2)\nprint(i)",
            "xs.first_ge(2)",
            needed,
        ),
        ("let i: Int = xs.max()\nprint(i)", "xs.max()", needed),
        ("print(f(xs.min()))", "xs.min()", needed),
        ("if xs.max() > 2: print(1)", "xs.max()", order),
        ("if 2 > xs.max(): print(1)", "xs.max()", order),
    ] {
        let (said, fixes) = mended(&format!("{head}{line}\n"));
        assert!(
            said.contains(&format!("`{x}` may be None: it {why}")),
            "{said}"
        );
        let titles: Vec<&str> = fixes.iter().map(|f| f.0.as_str()).collect();
        // Under `>`, which binds tighter than `??`, the default is written in parentheses.
        let or = if why == order {
            format!("({x} ?? -1)")
        } else {
            format!("{x} ?? -1")
        };
        let (or, bang) = (format!("write `{or}`: "), format!("write `{x}!`: "));
        assert!(
            titles[0].starts_with(&or) && titles[1].starts_with(&bang),
            "{titles:?}"
        );
        for (_, fixed) in &fixes {
            assert!(Opened::new(fixed).program().is_ok(), "{fixed}");
        }
    }
    // Two optionals ordered, or an optional of another type, have no one edit: said as before.
    for (line, text) in [
        (
            "if xs.max() > xs.min(): print(1)",
            "optional values can't be ordered with `>`",
        ),
        (
            "let s: Str = xs.max()\nprint(s)",
            "expected `Str`, found `?",
        ),
    ] {
        let (said, fixes) = mended(&format!("{head}{line}\n"));
        assert!(said.contains(text), "{said}");
        assert!(fixes.is_empty(), "{fixes:?}");
    }
}

#[test]
fn an_optional_index_never_defaults_to_a_negative_key() {
    let src = "let xs = [1, 2]\nlet ys = [3, 4, 5]\nprint(ys[xs.max()])\n";
    let (said, fixes) = mended(src);
    assert!(said.contains("`xs.max()` may be None"), "{said}");
    assert_eq!(fixes.len(), 1, "{said} {fixes:?}");
    assert!(fixes[0].1.contains("ys[xs.max()!]"), "{fixes:?}");
    assert!(Opened::new(&fixes[0].1).program().is_ok());
}

#[test]
fn optional_fixes_follow_the_expression_not_its_spacing() {
    for sum in ["x+1", "x + 1"] {
        let src = format!("let x: ?Int = Some(1)\nlet y: Int = {sum}\nprint(y)\n");
        let (said, fixes) = mended(&src);
        assert_eq!(fixes.len(), 2, "{said}");
        for (_, fixed) in fixes {
            assert!(fixed.contains(&format!("= ({sum})")), "{fixed}");
            assert!(Opened::new(&fixed).program().is_ok(), "{fixed}");
        }
    }
}

#[test]
fn each_interpolation_reports_its_own_optional() {
    let src = "let x: ?Int = None\nlet y: ?Int = None\nprint(\"{x} and {y}\")\n";
    let errors = Opened::new(src).program().err().expect("refused");
    assert_eq!(errors.len(), 2, "{errors:?}");
    for name in ["x", "y"] {
        let title = format!("write `{name}!`:");
        assert!(
            errors
                .iter()
                .any(|d| d.fixes.iter().any(|f| f.title.starts_with(&title))),
            "{errors:?}"
        );
    }
}

#[test]
fn a_bound_on_a_calls_result_never_edits_the_arguments_inside_it() {
    let head = "fn wrap(x: ?Int) -> List<?Int>: [x]\nlet m: ?Int = None\n";
    for line in ["print(wrap(m))", "print(\"{wrap(m)}\")"] {
        let (said, fixes) = mended(&format!("{head}{line}\n"));
        assert!(said.contains("`?Int` may be None"), "{said}");
        assert!(fixes.is_empty(), "{fixes:?}");
    }
}

#[test]
fn an_optional_in_a_strings_hole_is_said_there_with_no_std_fn_named() {
    let (said, fixes) = mended("let xs = [3, 1]\nprint(\"best {xs.max()} of {xs.len}\")\n");
    let text = "`xs.max()` may be None: it is a `?Int`, and the string needs the `Int` inside";
    assert!(said.contains(text), "{said}");
    assert!(!said.contains("put_piece"), "{said}");
    assert!(fixes[0].1.contains("{xs.max() ?? -1} of"), "{fixes:?}");
    assert!(fixes[1].1.contains("{xs.max()!} of"), "{fixes:?}");
    for (_, fixed) in &fixes {
        assert!(Opened::new(fixed).program().is_ok(), "{fixed}");
    }
    // Only an `Int` has a default to guess: any other hit keeps its type and gets `!` alone.
    let (said, fixes) = mended("let ws = [\"a\"]\nprint(\"at {ws.max()}\")\n");
    assert!(said.contains("`ws.max()` may be None"), "{said}");
    assert_eq!(fixes.len(), 1, "{fixes:?}");
    assert!(Opened::new(&fixes[0].1).program().is_ok(), "{fixes:?}");
}

#[test]
fn an_optional_written_loosely_is_parenthesized_by_its_fix() {
    let src = "let xs = [3, 1]\nlet big = true\nprint(if big: xs.max() else: xs.min())\n";
    let (_, fixes) = mended(src);
    for (_, fixed) in &fixes {
        assert!(Opened::new(fixed).program().is_ok(), "{fixed}");
    }
    let wrapped = "print((if big: xs.max() else: xs.min()) ?? -1)";
    assert!(fixes[0].1.contains(wrapped), "{fixes:?}");
    assert!(fixes[1].1.contains("xs.min())!)"), "{fixes:?}");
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
    for (src, expected) in [
        (
            "// mo\nprint(mo_order(3))\n",
            "// mo\nuse std.mo.mo_order\nprint(mo_order(3))\n",
        ),
        (
            "// mo\nuse std.mo.mo_steps // keep\nprint(mo_order(3))\n",
            "// mo\nuse std.mo.{mo_order, mo_steps} // keep\nprint(mo_order(3))\n",
        ),
    ] {
        let s = Opened::new(src);
        let diags = s.program().err().expect("refused");
        let d = diags
            .iter()
            .find(|d| {
                matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::UNRESOLVED_NAME)
            })
            .unwrap_or_else(|| panic!("{diags:?}"));
        let fix = d.fixes.first().expect("a fix");
        assert_eq!(fix.title, "add `use std.mo.mo_order`");
        let ((span, new), mut fixed) = (&fix.edits[0], src.to_string());
        fixed.replace_range(span.start as usize..span.end as usize, new);
        assert_eq!(fixed, expected);
    }
}

#[test]
fn an_unknown_name_without_a_candidate_never_invents_a_value() {
    for source in ["print(missing)\n", "print(missing(1))\n"] {
        let errors = Opened::new(source).program().err().expect("refused");
        let error = &errors[0];
        assert_eq!(error.code(), Some(cpl_diag::codes::UNRESOLVED_NAME.0));
        assert_eq!(
            error.help.as_deref(),
            Some("check the spelling of `missing` or declare it before this use")
        );
        assert!(error.fixes.is_empty(), "{source}: {error:?}");
    }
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

#[test]
fn fold_edits_require_a_function_and_preserve_argument_order() {
    for source in [
        "struct X(n: Int)\nprint([X(1)].fold(min))\n",
        "let n = 2\nprint([1, 2].fold(n))\n",
        "print([1, 2].fold((s, x) => s + x, read<Int>()))\n",
        "fn join(a: Int, b: Int) -> Int = a + b\nfn op() -> (Int, Int) -> Int = join\nprint(fold(op(), [1, 2]))\n",
    ] {
        let s = Opened::new(source);
        let errors = s.program().err().expect("refused");
        assert!(errors.iter().all(|d| d.fixes.is_empty()), "{source}");
        assert!(errors.iter().all(|d| !matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::EMPTY_FOLD_NO_IDENTITY)));
    }
}

#[test]
fn scan_edits_do_not_capture_names_or_duplicate_calls() {
    for source in [
        "let xs = [2, 3]\nlet out = xs.prefix_excl(*)\nlet pre = 4\nprint(pre)\n",
        "fn values() -> List<Int> = [2, 3]\nlet out = values().prefix_excl(*)\n",
        "let xs = [2, 3]\nlet out = if true: xs.prefix_excl(*) else: xs\n",
    ] {
        let s = Opened::new(source);
        let errors = s.program().err().expect("refused");
        assert!(errors.iter().all(|d| d.fixes.is_empty()), "{source}");
    }
}

#[test]
fn rejected_fold_keeps_independent_lambda_errors() {
    let s = Opened::new("print([1, 2].fold((x, y) => missing(x, y)))\n");
    let errors = s.program().err().expect("refused");
    let has = |code| {
        errors
            .iter()
            .any(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == code))
    };
    assert!(has(cpl_diag::codes::EMPTY_FOLD_NO_IDENTITY));
    assert!(has(cpl_diag::codes::UNRESOLVED_NAME));
    assert!(!has(cpl_diag::codes::INFERENCE_NEEDS_ANNOTATION));
}
