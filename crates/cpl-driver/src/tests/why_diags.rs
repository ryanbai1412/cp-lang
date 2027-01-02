//! What a type mismatch says wanted the type: the parameter, field, written type or result.

use super::{compile, diags, Checks, Opened, Roots};

/// The E0302 at `needle`, with its notes and the source its labels point at.
fn mismatch(src: &str, needle: &str) -> (Vec<String>, Vec<String>) {
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
    let at = src.find(needle).expect("needle") as u32;
    let d = (diags.iter())
        .find(|d| {
            matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::TYPE_MISMATCH)
                && d.at.as_ref().is_some_and(|a| a.span.start == at)
        })
        .unwrap_or_else(|| panic!("no E0302 at {needle:?}: {diags:?}"));
    let labels = (d.labels.iter())
        .map(|l| src[l.span.start as usize..l.span.end as usize].to_string())
        .collect();
    (d.notes.clone(), labels)
}

#[test]
fn an_argument_names_its_parameter() {
    let src = "fn f(a: Int, b: Str) -> Int = a\nprint(f(1, 2))\n";
    let (notes, _) = mismatch(src, "2)");
    assert_eq!(notes, ["`f`'s parameter `b` is `Str`"]);
}

#[test]
fn a_struct_value_names_its_field() {
    let src = "struct P(x: Int, name: Str)\nlet p = P(1, 2)\nprint(p.x)\n";
    let (notes, _) = mismatch(src, "2)");
    assert_eq!(notes, ["`P`'s field `name` is `Str`"]);
}

#[test]
fn a_let_points_at_its_written_type() {
    let src = "let x: Int = \"s\"\nprint(x)\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["Int"]);
}

#[test]
fn a_body_names_its_fn_result() {
    let src = "fn g() -> Int = \"no\"\nprint(g())\n";
    let (notes, _) = mismatch(src, "\"no\"");
    assert_eq!(notes, ["`g` returns `Int`"]);
}

#[test]
fn a_return_names_its_fn_result() {
    let src = "fn g(b: Bool) -> Int:\n    if b:\n        return \"no\"\n    1\nprint(g(true))\n";
    let (notes, _) = mismatch(src, "\"no\"");
    assert_eq!(notes, ["`g` returns `Int`"]);
}

#[test]
fn a_return_in_a_lambda_names_no_fn() {
    let src = "fn g() -> Int:\n    let f = (x: Int) -> Str => x\n    1\nprint(g())\n";
    let s = Opened::new(src);
    let diags = s.program().err().expect("refused");
    assert!(
        diags
            .iter()
            .all(|d| d.notes.iter().all(|n| !n.contains("`g` returns"))),
        "{diags:?}"
    );
}

#[test]
fn an_assignment_points_at_its_place() {
    let src = "var x = 1\nx = \"s\"\nprint(x)\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["x"]);
}

#[test]
fn an_if_in_a_let_points_at_its_written_type() {
    let src = "fn f(b: Bool):\n    let x: Int = if b: 1 else: \"s\"\n    print(x)\nf(true)\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["Int"]);
}

#[test]
fn an_if_argument_names_the_param() {
    let src =
        "fn g(x: Int) -> Int = x\nfn f(b: Bool) -> Int = g(if b: 1 else: \"s\")\nprint(f(true))\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`g`'s parameter `x` is `Int`"]);
}

#[test]
fn a_match_in_a_with_names_the_field() {
    let src = "struct P:\n    n: Int\nfn f(p: P, b: Bool) -> P = p with n: match b:\n    true => 1\n    false => \"s\"\nprint(f(P(n: 1), true).n)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`P`'s field `n` is `Int`"]);
}

#[test]
fn a_const_points_at_its_written_type() {
    let src = "const K: Int = \"s\"\nprint(K)\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["Int"]);
}

#[test]
fn a_loop_range_end_points_at_its_start() {
    let src = "fn f(a: Int):\n    for i in a..\"x\":\n        print(i)\nf(1)\n";
    let (_, labels) = mismatch(src, "\"x\"");
    assert_eq!(labels, ["a"]);
}

#[test]
fn a_comparison_points_at_its_other_side() {
    let src = "fn f(a: Int):\n    if a == \"x\":\n        print(1)\nf(1)\n";
    let (_, labels) = mismatch(src, "\"x\"");
    assert_eq!(labels, ["a"]);
}

#[test]
fn a_fallback_points_at_its_optional() {
    let src = "let m = Map<Int, Int>()\nlet x = m.get(1) ?? \"s\"\nprint(x)\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["m.get(1)"]);
}

#[test]
fn a_range_step_says_it_is_an_int() {
    let src = "fn f(a: Int):\n    for i in 0..a by \"x\":\n        print(i)\nf(1)\n";
    let (notes, _) = mismatch(src, "\"x\"");
    assert_eq!(notes, ["a range's step is `Int`"]);
}

#[test]
fn an_index_assignment_points_at_its_cell() {
    let src = "var a = [1, 2]\na[0] = \"x\"\nprint(a)\n";
    let (_, labels) = mismatch(src, "\"x\"");
    assert_eq!(labels, ["a[0]"]);
}

#[test]
fn a_with_update_names_its_field() {
    let src =
        "struct P(x: Int, name: Str)\nlet p = P(1, \"a\")\nlet q = p with name: 2\nprint(q.x)\n";
    let (notes, _) = mismatch(src, "2\nprint");
    assert_eq!(notes, ["`P`'s field `name` is `Str`"]);
}

#[test]
fn a_failed_branch_join_cannot_choose_the_type_of_its_consumer() {
    for body in [
        "abs((if true: 1 else: false))",
        "abs((if true: false else: 1))",
        "1 + (if true: 1 else: false)",
        "[1, 2][if true: 1 else: false]",
    ] {
        let src = format!("print({body})\n");
        let ds = diags(&src);
        assert_eq!(ds.len(), 1, "{src}: {ds:?}");
        assert_eq!(ds[0].code(), Some(cpl_diag::codes::TYPE_MISMATCH.0));
        assert_eq!(ds[0].labels.len(), 1, "{src}: {ds:?}");
        assert!(ds[0].message.contains("branches"), "{src}: {ds:?}");
    }
}

#[test]
fn an_unknown_arm_does_not_hide_an_invalid_use_of_the_known_arm() {
    let ds = diags("print(abs((if true: missing else: false)))\n");
    assert_eq!(ds.len(), 2, "{ds:?}");
    assert!(
        ds.iter()
            .any(|d| d.code() == Some(cpl_diag::codes::MISSING_IMPL.0)),
        "{ds:?}"
    );
    assert!(ds
        .iter()
        .any(|d| d.code() == Some(cpl_diag::codes::UNRESOLVED_NAME.0)));
}

#[test]
fn a_bad_branch_does_not_silence_a_bad_condition() {
    let ds = diags("print(abs((if missing: 1 else: false)))\n");
    assert_eq!(ds.len(), 2, "{ds:?}");
    assert!(ds
        .iter()
        .any(|d| d.code() == Some(cpl_diag::codes::UNRESOLVED_NAME.0)));
    assert!(ds
        .iter()
        .any(|d| d.code() == Some(cpl_diag::codes::TYPE_MISMATCH.0)));
}

#[test]
fn a_branch_disagreement_names_both_arms_in_source_order() {
    let src = "fn f(a: Int):\n    let x = if a > 0: 1 else: \"s\"\n    print(x)\nf(1)\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["1"]);
    let ds = diags(src);
    assert_eq!(
        ds[0].message,
        "the branches give different types: `Int` and `Str`"
    );
}

#[test]
fn a_prefix_operand_says_what_its_operator_takes() {
    let src = "fn f(a: Str):\n    print(not a)\nf(\"x\")\n";
    let (notes, _) = mismatch(src, "a)");
    assert_eq!(notes, ["`not` takes `Bool`"]);
}

#[test]
fn a_repeat_count_says_it_is_an_int() {
    let src = "repeat \"s\":\n    print(1)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["a `repeat` count is `Int`"]);
}

#[test]
fn a_for_range_start_says_what_it_counts() {
    let src = "for i in \"a\"..3:\n    print(i)\n";
    let (notes, _) = mismatch(src, "\"a\"");
    assert_eq!(
        notes,
        ["a `for` range counts `Int`s or a domain's positions"]
    );
}

#[test]
fn an_if_arm_in_a_result_names_the_fn() {
    let src =
        "fn f(b: Bool) -> Int:\n    if b:\n        1\n    else:\n        \"s\"\nprint(f(true))\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`f` returns `Int`"]);
}

#[test]
fn an_if_expression_result_names_the_fn() {
    let src = "fn f(b: Bool) -> Int = if b: 1 else: \"s\"\nprint(f(true))\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`f` returns `Int`"]);
}

#[test]
fn a_match_arm_in_a_result_names_the_fn() {
    let src = "fn f(b: Bool) -> Int:\n    match b:\n        true => 1\n        false => \"s\"\nprint(f(true))\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`f` returns `Int`"]);
}

#[test]
fn a_domain_membership_says_what_positions_are() {
    let src = "domain V = 0..5\nif \"s\" in V:\n    print(1)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["the domain's positions are `Int`"]);
}

#[test]
fn a_label_never_covers_the_mismatch_itself() {
    let src = "fn f(a: Int):\n    if 1 < a < \"x\":\n        print(1)\nf(2)\n";
    let (_, labels) = mismatch(src, "\"x\"");
    assert!(labels.is_empty(), "{labels:?}");
}

#[test]
fn a_list_element_says_what_the_list_holds() {
    let src = "let xs = [1, \"s\"]\nprint(xs)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["the list holds `Int`"]);
}

#[test]
fn a_comprehension_says_what_the_list_holds() {
    let src = "let xs: List<Int> = [x for x in [\"a\"]]\nprint(xs)\n";
    let (notes, _) = mismatch(src, "x for");
    assert_eq!(notes, ["the list holds `Int`"]);
}

#[test]
fn a_literal_pattern_points_at_what_is_matched() {
    let src =
        "fn f(s: Str) -> Int:\n    match s:\n        1 => 1\n        _ => 2\nprint(f(\"a\"))\n";
    let (_, labels) = mismatch(src, "1 =>");
    assert_eq!(labels, ["s"]);
}

#[test]
fn a_scalar_literal_pattern_points_at_what_is_matched() {
    let src =
        "fn f(s: Int) -> Int:\n    match s:\n        \"a\" => 1\n        _ => 2\nprint(f(1))\n";
    let (_, labels) = mismatch(src, "\"a\"");
    assert_eq!(labels, ["s"]);
}

#[test]
fn a_domain_position_says_what_positions_are() {
    let src = "domain V = 0..5\nlet v = V(\"s\")\nprint(v.ord)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["the domain's positions are `Int`"]);
}

#[test]
fn a_domain_method_argument_names_its_parameter() {
    let src = "domain V = 0..5\nprint(V.nth(\"s\").ord)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("`nth`'s parameter"), "{notes:?}");
}

#[test]
fn a_nested_fn_result_points_at_its_written_type() {
    let src = "fn f(b: Bool) -> Int:\n    fn g(c: Bool) -> Int:\n        if c:\n            1\n        else:\n            \"s\"\n    g(b)\nprint(f(true))\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["Int"]);
}

#[test]
fn a_lambda_result_points_at_its_written_type() {
    let src = "let h = (c: Bool) -> Int => if c: 1 else: \"s\"\nprint(h(true))\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["Int"]);
}

#[test]
fn a_lambda_value_body_points_at_its_written_type() {
    let src = "let h = (c: Bool) -> Int => \"s\"\nprint(h(true))\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["Int"]);
}

#[test]
fn a_keep_assignment_points_at_its_place() {
    let src = "var m = 3\nm min= \"s\"\nprint(m)\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["m"]);
}

#[test]
fn a_yield_says_what_its_generator_yields() {
    let src = "fn gen() -> yields Int:\n    yield \"s\"\nfor x in gen(): print(x)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`gen` yields `Int`"]);
}

#[test]
fn a_generator_body_says_what_it_yields() {
    let src = "fn gen() -> yields Int = [\"s\"]\nfor x in gen(): print(x)\n";
    let (notes, _) = mismatch(src, "[\"s\"]");
    assert_eq!(notes, ["`gen` yields `Int`"]);
}

#[test]
fn a_logic_operand_says_what_its_operator_takes() {
    let (notes, _) = mismatch("let b = 1 and true\n", "1 and");
    assert_eq!(notes, ["`and` takes `Bool`s"]);
}

#[test]
fn an_optional_fallback_points_at_the_optional() {
    let src = "let a: ?Int = None\nlet s: ?Str = None\nlet c = a ?? s\n";
    let (_, labels) = mismatch(src, "s\n");
    assert_eq!(labels, ["a"]);
}

#[test]
fn an_optional_parameter_says_its_whole_type() {
    let src = "fn f(p: ?Int) -> Int = p ?? 0\nprint(f(\"s\"))\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`f`'s parameter `p` is `?Int`"]);
}

#[test]
fn a_char_domain_end_points_at_its_start() {
    let src = "domain C = 'a'..=\"z\"\nprint(C.len)\n";
    let (_, labels) = mismatch(src, "\"z\"");
    assert_eq!(labels, ["'a'"]);
}

#[test]
fn a_method_argument_names_its_parameter() {
    let src = "struct P:\n    n: Int\nimpl P:\n    fn add(self, k: Int) -> Int = self.n + k\nprint(P(1).add(\"s\"))\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`add`'s parameter `k` is `Int`"]);
}

#[test]
fn a_domain_end_says_what_positions_are() {
    let src = "domain V = 0..\"s\"\nprint(V.count)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["the domain's positions are `Int`"]);
}

#[test]
fn a_filled_array_points_at_its_written_type() {
    let (notes, labels) = mismatch("var a: [3]Int = \"s\"\nprint(a[0])\n", "\"s\"");
    assert_eq!((notes, labels), (vec![], vec!["[3]Int".to_string()]));
}

#[test]
fn a_field_walk_names_the_field_it_fills() {
    let src = "struct P:\n    x: Int\nlet p = P(\"s\" for _ in fields(P))\nprint(p.x)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`P`'s field `x` is `Int`"]);
}

#[test]
fn a_default_names_its_parameter() {
    let src = "fn f(x: Int = \"s\") -> Int = x\nprint(f())\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["`f`'s parameter `x` is `Int`"]);
}

#[test]
fn an_arithmetic_operand_points_at_its_other_side() {
    let (_, labels) = mismatch("let x: U64 = 1\nprint(x + 1.5)\n", "x +");
    assert_eq!(labels, ["1.5"]);
    let (notes, labels) = mismatch("print(true + true)\n", "true +");
    assert_eq!(
        (notes, labels),
        (vec!["`+` takes `Int`s".to_string()], vec![])
    );
    let (notes, _) = mismatch("print(1 << 1.5)\n", "1.5");
    assert_eq!(notes, ["`<<` takes `Int`s"]);
}

#[test]
fn a_cut_end_says_what_positions_are() {
    let src = "var u: [0..4]Int = [1, 2, 3, 4]\nprint(u[1..\"s\"])\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["the domain's positions are `0..=3`"]);
}

#[test]
fn a_context_default_is_read_where_written() {
    let src = "context opt:\n    k: Int = \"s\"\n\nprint(opt.k)\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["context `opt`'s field `k` is `Int`"]);
}

#[test]
fn a_with_value_read_in_a_callee_is_read_at_its_with() {
    let src = "context opt:\n    k: Int = 2\n\nfn show_k() uses opt = print(opt.k)\n\nwith opt(k: \"s\"):\n    show_k()\n";
    let (notes, _) = mismatch(src, "\"s\"");
    assert_eq!(notes, ["context `opt`'s field `k` is `Int`"]);
}

#[test]
fn a_fn_value_argument_says_which_parameter_it_fills() {
    let src = "let f = (a: Int, b: Str) => a\nprint(f(1, 2))\n";
    let (notes, _) = mismatch(src, "2)");
    assert_eq!(notes, ["parameter 2 of the fn called is `Str`"]);
}

#[test]
fn a_nested_fn_without_a_result_type_points_at_its_header() {
    let src = "fn f():\n    fn g():\n        return 5\n    g()\nf()\n";
    let (_, labels) = mismatch(src, "5");
    assert_eq!(labels, ["()"]);
}

#[test]
fn an_open_lambda_result_points_at_the_return_that_fixed_it() {
    let src = "fn f():\n    let g = (c: Bool) =>\n        if c: return 1\n        \"s\"\n    print(g(true))\nf()\n";
    let (_, labels) = mismatch(src, "\"s\"");
    assert_eq!(labels, ["1"]);
}

#[test]
fn infix_xor_explains_both_operators_and_keeps_xor_as_a_name() {
    for (a, b, op) in [("true", "false", "!="), ("3", "5", "^")] {
        let src = format!("let a = {a}\nlet b = {b}\nlet x = (a xor b)\n");
        let ds = diags(&src);
        assert_eq!(ds.len(), 1, "{ds:#?}");
        assert!(
            ds[0].to_string().contains(&format!("a {op} b")),
            "{}",
            ds[0]
        );
        compile(
            &src.replace("xor", op),
            &Roots::std(),
            false,
            None,
            Checks::CHECKED,
        )
        .expect("suggestion compiles");
    }
    let src = "fn xor(a: Int, b: Int) -> Int = a ^ b\nprint(xor(3, 5))\n";
    compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("ordinary function");
}

#[test]
fn none_shows_how_to_start_a_running_minimum() {
    for (init, slot, ty) in [
        ("None", "dist", "?Int"),
        ("[V]None", "dist[V(2)]", "[V]?Int"),
    ] {
        let src =
            format!("domain V = 1..=3\nvar dist = {init}\n{slot} min= 4\nprint({slot} ?? -1)\n");
        let ds = diags(&src);
        assert_eq!(ds.len(), 1, "{ds:#?}");
        let declaration = format!("var dist: {ty} = {init}");
        assert!(ds[0].to_string().contains(&declaration), "{}", ds[0]);
        let fixed = src.replace(&format!("var dist = {init}"), &declaration);
        compile(&fixed, &Roots::std(), false, None, Checks::CHECKED).expect("suggestion compiles");
    }
}
