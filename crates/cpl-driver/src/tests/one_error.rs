//! A refusal is said once: what follows from an error says nothing more.

use super::*;

#[test]
fn lifted_arithmetic_only_needs_a_fallback_when_the_value_fits() {
    let xs = "let xs = [1, 2]\n";
    for (body, expected) in [
        ("let a = xs.max() + 1\nprint(a)", "`a` may be None"),
        (
            "let a = xs.max() + \"x\"",
            "`?Int` does not implement `Add<Str>`",
        ),
    ] {
        let ds = diags(&format!("{xs}{body}\n"));
        assert_eq!(ds.len(), 1, "{ds:#?}");
        assert!(ds[0].to_string().contains(expected), "{}", ds[0]);
    }
}

#[test]
fn operator_help_only_suggests_impls_the_module_can_declare() {
    let source = "domain K = 0..4\nlet s = Subset<K>.full\n";
    for (rhs, help) in [
        ("K(1)", "expects `Subset<K>` on the right"),
        ("Bit(1)", "write `impl Sub<Bit> for Subset<K>`"),
    ] {
        let ds = diags(&format!("{source}struct Bit(i: Int)\nprint(s - {rhs})\n"));
        assert_eq!(ds.len(), 1, "{ds:#?}");
        assert_eq!(ds[0].code(), Some(cpl_diag::codes::MISSING_IMPL.0));
        assert!(ds[0].to_string().contains(help), "{}", ds[0]);
    }
}

/// A diagnostic's span is in the user's file, past the modules placed before it.
/// Link stops at an instantiation that does not end, leaving a partial program; ownership
/// walks none of it, so link's error is the program's one diagnostic. Growth through a
/// trait's fn is the one check's R08.2.10 edges do not follow yet (decision 722).
#[test]
fn an_instantiation_that_does_not_end_is_links_one_error() {
    let src = "trait Foo:\n    fn f(self) -> Int\nstruct Box<T>:\n    v: T\n\
               fn go<T: Foo>(x: T) -> Int = x.f()\nimpl Foo for Box<T>:\n    \
               fn f(self) -> Int = go(Box(v: self))\nimpl Foo for Int:\n    \
               fn f(self) -> Int = self\nprint(go(Box(v: 1)))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].starts_with("link: program:5:1: E0319"), "{ds:#?}");
}

/// A fn passing itself a closure that holds its own function argument grows without end:
/// check's R08.2.10 edges find it before link instantiates anything (decision 722).
#[test]
fn a_closure_wrapped_on_every_call_is_checks_one_error() {
    let src = include_str!("../../tests/programs/t05_recursive_closure.cp");
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].starts_with("check: program:12:5: E0319"), "{ds:#?}");
}

#[test]
fn diagnostic_is_placed_in_the_program() {
    let src = "let a = 1\nlet b = 2\nprint(a +  zz)\n";
    let d = &diags(src)[0];
    let at = d.at.as_ref().expect("placed");
    assert_eq!((at.file.as_str(), at.line, at.col), (PROGRAM, 3, 12));
    assert_eq!(&src[at.span.start as usize..at.span.end as usize], "zz");
    assert_eq!(
        d.to_string(),
        "check: program:3:12: E0201: no `zz` in scope, and not in the stdlib (yet)\n  = help: check the spelling of `zz` or declare it before this use"
    );
}

/// A bound a default's expression leaves is placed in the default, not by the caller's item
/// (R06.1.5).
#[test]
fn a_defaults_bound_is_placed_in_the_default() {
    let src = "fn g<T>(xs: List<T>, of: T -> F64 = x => F64(x)) -> F64 = 0.0\nprint(g([\"a\"]))\n";
    let d = &diags(src)[0];
    let at = d.at.as_ref().expect("placed");
    assert_eq!((at.file.as_str(), at.line, at.col), (PROGRAM, 1, 42), "{d}");
}

/// A fn refused as declared is that one refusal: its body and its calls say nothing more.
#[test]
fn a_refused_fn_is_one_refusal() {
    let src = "@cache\nfn f(n: Int) -> Int = n + nope\nprint(f(3) + 1, f(true).len)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds, ["decls: program:1:1: slice: decorator `@cache`"]);
}

/// A refusal names what is not built in the user's words, never the parser's name for it.
#[test]
fn a_refusal_names_the_construct_as_written() {
    let ds: Vec<String> = diags("let x = 1.5\nprint(x % 2.0)\n")
        .iter()
        .map(|d| d.to_string())
        .collect();
    assert!(
        ds.iter()
            .any(|d| d.ends_with("slice: this operator on `F64`")),
        "{ds:?}"
    );
}

/// A diagnostic is data: its code, its place in its file and, for a refusal, the feature.
#[test]
fn a_diagnostic_is_its_code_place_and_feature() {
    let json = |src: &str| (diags(src).iter().map(|d| d.json())).collect::<Vec<_>>();
    let verdict = &json("print(1)\nlet x: Int = \"a\"\n")[0];
    for part in [
        r#""schema":"cpl-diag/1""#,
        r#""code":"E0302""#,
        r#""file":"program""#,
        r#""line":2"#,
        r#""refusal":null"#,
    ] {
        assert!(verdict.contains(part), "{part} in {verdict}");
    }
    let refusal = &json("let x = 1.5\nprint(x % 2.0)\n")[0];
    for part in [
        r#""code":"E0501""#,
        r#""refusal":"FloatOperator""#,
        r#""text":"check: program:2:7: slice: "#,
    ] {
        assert!(refusal.contains(part), "{part} in {refusal}");
    }
}

/// A refusal under a written type, on a `let` or a lambda's parameter, prints its feature
/// text: a refusal re-reported by its text alone was an empty E9999 (core-01/mod-pow).
#[test]
fn a_refusal_prints_its_feature_text() {
    let src = "type Z = Str of \"01\"\nlet x: Z = \"0\"\nlet f = (y: Z) => y\nprint(x)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert!(ds.iter().all(|d| !d.contains("E9999")), "{ds:?}");
    let typed = |line: u32| format!("check: program:{line}:");
    for line in [2, 3] {
        let at = ds.iter().find(|d| d.starts_with(&typed(line)));
        assert!(
            at.is_some_and(|d| d.contains("slice: type Alphabet")),
            "line {line}: {ds:?}"
        );
    }
}

/// A `let .. else` of an error binds its name to the error: its uses say nothing more.
#[test]
fn a_let_else_of_an_error_binds_the_error() {
    let src = "let order = nope(3) else:\n    return\nprint(order[0], order.len)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds, ["check: program:1:13: E0201: no `nope` in scope, and not in the stdlib (yet)\n  = help: check the spelling of `nope` or declare it before this use"]);
}

/// A `let` of a refused value leaves its name the error, so its uses say nothing more.
#[test]
fn a_refused_value_leaves_its_name_the_error() {
    let only_refusals = |src: &str| {
        let ds = diags(src);
        assert!(
            ds.iter().all(Diag::is_refusal),
            "{:?}",
            ds.iter().map(|d| d.to_string()).collect::<Vec<_>>()
        );
    };
    only_refusals("enum P<T> = One(a: T) | Empty\nlet v = P<Int>\nlet q = v + 1\nprint(q.nope)\n");
}

/// `x = v` with no `x` declared says so once, as old does: the later use says nothing more.
#[test]
fn a_name_assigned_before_it_is_declared_is_one_error() {
    let ds: Vec<String> = diags("x = 5\nprint(x)\n")
        .iter()
        .map(|d| d.to_string())
        .collect();
    assert_eq!(ds, ["check: program:1:1: E0201: `x` is assigned before it is declared\n  = help: a name is declared where it first gets a value: `let x = ...`"]);
}

/// A spelling from another language gets the habit table's help, as old gives it.
#[test]
fn a_foreign_name_gets_its_habit_help() {
    use cpl_diag::habits::{help, Kind};
    for (src, name, kind) in [
        ("print(stoi(\"3\"))\n", "stoi", Kind::Call),
        ("print(True)\n", "True", Kind::Value),
    ] {
        let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
        let want = format!(
            "no `{name}` in scope\n  = help: {}",
            help(kind, name).unwrap()
        );
        assert!(ds.len() == 1 && ds[0].ends_with(&want), "{src}: {ds:?}");
    }
}

/// `None` beside an operand that is the error is the error, and so is the comparison.
#[test]
fn none_beside_an_error_says_nothing_more() {
    let src = "print(nope(3) == None)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds, ["check: program:1:7: E0201: no `nope` in scope, and not in the stdlib (yet)\n  = help: check the spelling of `nope` or declare it before this use"]);
}

/// A missing impl is named at its root, in the spelling the program writes: `print(xs)` on a
/// `List<?Int>` is `?Int` lacking `Show`, not the pack of arguments lacking `ShowAll` (R10.3.7).
/// An impl that never says its associated type is that one error: the type it leaves is said
/// by it, so a body reading the type says nothing more.
#[test]
fn an_unsaid_associated_type_is_one_error() {
    let src = "trait Box:\n    type Item\n    fn get(self) -> Self.Item\nstruct IntBox: v: Int\n\
               impl Box for IntBox:\n    fn get(self) -> Int = self.v\n\
               fn take<B: Box>(b: B) -> B.Item:\n    return b.get()\nlet x = take(IntBox(4))\nprint(x)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(
        ds[0].contains("program:5:1: E0606: `impl Box` does not say"),
        "{ds:#?}"
    );
}

#[test]
fn a_missing_impl_names_the_part_that_lacks_it() {
    let part = "`?Int` may be None, and `Show` needs the `Int` inside";
    let one = "`x` may be None: it is a `?Int`, and `print` needs the `Int` inside";
    for (src, at, said) in [
        ("let xs: List<?Int> = [None]\nprint(xs)\n", "2:1", part),
        ("let x: ?Int = None\nprint(1, x, sep: \",\")\n", "2:10", one),
        (
            "let xs: List<List<?Int>> = [[None]]\nprint(\"{xs}\")\n",
            "2:9",
            part,
        ),
    ] {
        let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
        let head = format!("check: program:{at}: E0606: {said}");
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].starts_with(&head), "{ds:?}");
    }
}

/// A refused local item shadows the name outside (std.geometry's `Pt`): its uses are the error.
#[test]
fn a_refused_local_item_shadows_and_says_nothing_more() {
    let src = "use std.geometry.{Pt}\nfn f() -> Int:\n    struct Pt<T>: v: T, w: Int\n    let p = Pt(1, 4)\n    p.w\nprint(f())\n";
    let ds = diags(src);
    assert!(
        ds.len() == 1 && ds[0].is_refusal(),
        "{:?}",
        ds.iter().map(|d| d.to_string()).collect::<Vec<_>>()
    );
}

/// Type arguments on an unknown name report the unknown name, not a refusal.
#[test]
fn type_arguments_on_an_unknown_name_report_the_name() {
    let src = "fn f<K>() -> Int:\n    var m = HashMop<K, Int>()\n    0\nprint(f<Int>())\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(
        ds,
        ["check: program:2:13: E0201: no `HashMop` in scope\n  = help: did you mean `HashMap`?"]
    );
}

/// A refused domain is the error: its uses give no verdict of their own.
#[test]
fn uses_of_a_refused_domain_say_nothing_more() {
    let src = "domain R = 0..2\ndomain P = R | R\nlet q = P(1)\nprint(P.count + q)\n";
    let verdicts: Vec<String> = (diags(src).iter())
        .map(|d| d.to_string())
        .filter(|d| !d.contains("slice:"))
        .collect();
    assert_eq!(verdicts, Vec::<String>::new());
}

/// Assigning, or lending `mut`, a place that is the error says nothing more.
#[test]
fn writing_an_error_place_says_nothing_more() {
    let only_refusals = |src: &str| {
        let ds = diags(src);
        assert!(
            ds.len() == 1 && ds[0].is_refusal(),
            "{:?}",
            ds.iter().map(|d| d.to_string()).collect::<Vec<_>>()
        );
    };
    only_refusals("enum P<T> = One(a: T) | Empty\nvar p = P<Int>\np += 10\nprint(p)\n");
    let lent: Vec<String> = (diags("var b = [3, 1, 2]\nreverse(mut nope(b))\nprint(b[0])\n"))
        .iter()
        .map(|d| d.to_string())
        .filter(|d| d.starts_with("check: program"))
        .collect();
    assert_eq!(lent, ["check: program:2:13: E0201: no `nope` in scope, and not in the stdlib (yet)\n  = help: check the spelling of `nope` or declare it before this use"]);
}

/// A bound test that fails to check leaves the branch it narrows unchecked: it relies on
/// the bound.
#[test]
fn a_bound_test_in_error_says_nothing_of_its_branch() {
    let src = "trait Ch:\n    fn ch(self) -> Int\nfn f<M>(m: M) -> Int:\n    if M: Nope:\n        return m.ch()\n    0\nprint(f(3))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds, ["check: program:4:11: E0204: unknown trait `Nope`"]);
}

/// `in` with an operand that is the error is the error, as `binary` is.
#[test]
fn in_beside_an_error_says_nothing_more() {
    let ds: Vec<String> = (diags("let b = nope(3) in [1, 2]\nprint(b)\n").iter())
        .map(|d| d.to_string())
        .collect();
    assert_eq!(ds, ["check: program:1:9: E0201: no `nope` in scope, and not in the stdlib (yet)\n  = help: check the spelling of `nope` or declare it before this use"]);
}

#[test]
fn a_direct_constant_cycle_is_reported_once() {
    let ds = Opened::new("const A = A + 1\nprint(A)\n").typed();
    assert_eq!(ds.iter().map(|d| d.code.0).collect::<Vec<_>>(), ["E0209"]);
}

/// A cycle of constants is one error at each constant, in either order.
#[test]
fn slow_a_constant_cycle_is_said_once_whatever_its_order() {
    for src in [
        "const A = B + 1\nconst B = A + 1\nprint(A)\n",
        "const B = A + 1\nconst A = B + 1\nprint(B)\n",
    ] {
        let s = Opened::new(src);
        let said: Vec<_> = (s.typed().iter()).map(|d| d.code.0).collect();
        assert_eq!(said, ["E0209", "E0209"], "{src}");
    }
}

/// An error type that comes from another item's diagnostic is not a checker bug: `kd` holds
/// the `Kind` a broken `type` line left an error, and the line's own diagnostic says why
/// (recovery mutant: `=` for `==`).
#[test]
fn an_error_type_from_a_broken_item_says_no_internal_error() {
    let src = "type Kind == (done: Bool, back: Bool)\nfn f(k: Kind) -> Kind:\n    \
               let kd = k\n    kd\nprint(1)\n";
    let ds = diags(src);
    assert!(!ds.is_empty());
    assert!(
        ds.iter()
            .all(|d| d.code() != Some(cpl_diag::codes::INTERNAL.0)),
        "{ds:#?}"
    );
}

/// An assignment with nothing before its `=` writes no place: its value is checked once, not
/// also as the place (recovery mutant: `:` for `=` in `if let y = x.next: r[x] = ..`).
#[test]
fn an_assignment_with_no_place_checks_its_value_once() {
    let src = "var r: [1..=3]Int = 0\nfor x in 1..=3:\n    if let y = x = r[x] = 1\n";
    let ds = diags(src);
    assert!(!ds.is_empty());
    assert!(
        ds.iter()
            .all(|d| d.code() != Some(cpl_diag::codes::INTERNAL.0)),
        "{ds:#?}"
    );
}

/// A file's diagnostics have spans in it: one placed in a library module follows from the
/// program's own and is dropped, and said alone it names where it is from the file's start.
#[test]
fn a_diagnostic_in_a_library_module_keeps_out_of_the_files_spans() {
    let placed = |file: &str, start: u32| Diag {
        at: Some(At {
            file: file.into(),
            span: cpl_diag::Span::new(start, start + 1),
            line: 3,
            col: 4,
        }),
        ..Diag::internal(&cpl_db::db::DbError::Table { of: "test" })
    };
    let (mine, std) = (placed(PROGRAM, 5), placed("std.seq", 10949));
    let both = crate::host::in_program(&[mine.clone(), std.clone()]);
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].1.span, cpl_diag::Span::new(5, 6));
    let alone = crate::host::in_program(&[std]);
    assert_eq!(alone[0].1.span, cpl_diag::Span::new(0, 0));
    assert!(
        alone[0].1.message.starts_with("in `std.seq` at 3:4: "),
        "{alone:?}"
    );
}

/// A type's error is said at the type, not at the file's start (recovery mutant: a fn whose
/// result names its parameter, `-> (loc: [n]Int, ..)`).
#[test]
fn an_unknown_type_in_a_signature_is_said_at_the_type() {
    let src =
        "fn f(n: Int) -> (loc: [n]Int, k: Int):\n    (loc: [n] i => i, k: 1)\nprint(f(3).k)\n";
    let ds = diags(src);
    assert!(!ds.is_empty());
    assert!(
        ds.iter()
            .all(|d| d.at.as_ref().is_some_and(|a| a.span.start > 0)),
        "{ds:#?}"
    );
}

/// A type the parser could not finish is the error type, so nothing that uses it is diagnosed
/// again: only the syntax error is said.
#[test]
fn a_half_written_type_is_said_once() {
    let src = "fn top(xs: List<) -> Int:\n    xs.len()\nlet v: List<Int> = [1, 2]\nprint(top(v))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert!(ds.iter().all(|d| d.contains("E01")), "{ds:?}");
}

/// `>` for `->` keeps the fn's result type, so its uses are checked against it, not `()`.
#[test]
fn a_result_arrow_missing_its_dash_is_the_one_error() {
    let src =
        "fn tops(u: Int) > (a: Int, b: Int):\n    (a: u, b: u)\nlet t = tops(3)\nprint(t.a)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:?}");
}

/// An unknown name in an alias's type is said in the alias, once, not at each use of it.
#[test]
fn an_unknown_name_in_an_alias_is_said_in_the_alias_once() {
    let src = "type Ranked = (kd: Kindx, top: List<Int>)\nfn f(r: Ranked) -> Int = 0\n\
               fn g(r: Ranked, s: Ranked) -> Int = 0\nprint(f((kd: 1, top: [])))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert!(ds[0].contains("program:1:20: E0204"), "{ds:?}");
}

/// A static getter can resolve even with a broken type argument. Never execute
/// that getter with a fabricated domain size.
#[test]
fn a_domain_alias_reports_its_bad_argument_once_across_static_reads() {
    for (arg, code) in [("Missing", "E0204"), ("k", "E0302"), ("4", "E0302")] {
        let src = format!(
            "let k: Int = read()\ntype A = Subset<{arg}>\nprint(A.count)\nprint(A.full.len)\n"
        );
        let ds = diags(&src);
        assert_eq!(ds.len(), 1, "{arg}: {ds:?}");
        let message = ds[0].to_string();
        assert!(
            message.contains("program:2:") && message.contains(code),
            "{message}"
        );
        if arg == "k" {
            assert!(
                ds[0]
                    .help
                    .as_deref()
                    .unwrap_or_default()
                    .contains("domain D = 0..k"),
                "{ds:?}"
            );
        }
    }
    let src = "let k: Int = read()\ndomain K = 0..k\ntype A = Subset<K>\nprint(A.count)\n";
    let program = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(program.run("4\n").output, "16\n");
}

#[test]
fn static_reads_check_the_arity_of_the_written_type() {
    for body in [
        "print(Subset<K, K>.count)",
        "type A = Subset<K, K>\nprint(A.count)",
        "domain A = Subset<K, K>\nprint(A.count)",
    ] {
        let ds = diags(&format!("domain K = 0..4\n{body}\n"));
        assert_eq!(ds.len(), 1, "{body}: {ds:?}");
        assert!(ds[0].to_string().contains("E0303"), "{body}: {ds:?}");
    }
}

#[test]
fn a_count_in_angle_brackets_gets_a_domain_and_alias_example() {
    let ds = diags("let k = 4\ndomain A = Subset<k>\nprint(A.count)\n");
    assert_eq!(ds.len(), 1, "{ds:?}");
    let help = ds[0].help.as_deref().unwrap_or_default();
    assert!(
        help.contains("domain D = 0..k") && help.contains("type A = Subset<D>"),
        "{ds:?}"
    );
}

#[test]
fn direct_domain_uses_reject_bad_type_arguments() {
    for (arg, code) in [("Missing", "E0204"), ("k", "E0302"), ("4", "E0302")] {
        for use_site in [
            format!("domain A = Subset<{arg}>\nprint(A.count)"),
            format!("print(Subset<{arg}>.count)"),
        ] {
            let ds = diags(&format!("let k = 4\n{use_site}\n"));
            assert_eq!(ds.len(), 1, "{use_site}: {ds:?}");
            assert!(ds[0].to_string().contains(code), "{use_site}: {ds:?}");
        }
    }
}

#[test]
fn a_position_from_a_domain_type_suggests_the_alias_that_keeps_its_operations() {
    for original in ["Subset<K>", "K.subsets"] {
        let src =
            format!("domain K = 0..4\ndomain A = {original}\nfn both(a: A, b: A) -> A = a & b\n");
        let ds = diags(&src);
        assert_eq!(ds.len(), 1, "{ds:?}");
        let help = ds[0].help.as_deref().unwrap_or_default();
        assert!(help.contains(&format!("type A = {original}")), "{ds:?}");
        let fixed = src.replace("domain A", "type A");
        compile(&fixed, &Roots::std(), false, None, Checks::CHECKED).expect("alias keeps &");
    }
}

/// A top-level `let` whose written type the parser could not read binds its global to the
/// error type: the parser's error is the one said, not an internal one.
#[test]
fn a_top_let_with_a_half_written_type_is_said_once() {
    let ds: Vec<String> = (diags("var order: List<\nprint(1)\n").iter())
        .map(|d| d.to_string())
        .collect();
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert!(ds[0].contains("E0105"), "{ds:?}");
}

/// A fn whose body was never written (its lines lost their indent) has no value to check:
/// the parser's error is the one said, not a `()` result.
#[test]
fn a_body_left_unwritten_is_said_once() {
    let src = "fn top(u: Int) -> Int:\nprint(top(1))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert!(ds[0].contains("E0103"), "{ds:?}");
}

/// A line between two levels stays in the inner block, and the lines after it at its
/// indent too: the loop's `k` is still in scope there, so the indent is the one error.
#[test]
fn a_line_between_two_levels_stays_in_its_block() {
    let src = "fn f(n: Int) -> Int:\n    var s = 0\n    for k in 0..n:\n            s += k\n        s += k\n        s += 1\n    s\nprint(f(2))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert!(ds[0].contains("program:5:1: E0002"), "{ds:?}");
}

/// A nested `fn` read as a value inside itself, by a call that is refused, is read once: its
/// one error, and its token resolves once.
#[test]
fn a_refused_call_reads_its_own_fn_once() {
    let src = "fn main():\n    fn record(r: Int):\n        print(record)\nmain()\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].contains("does not implement `Show`"), "{ds:#?}");
}

/// `domain P` in a parameter binds nothing: that is its one error, not an error type no
/// diagnostic explains.
#[test]
fn a_domain_binder_in_a_parameter_is_one_error() {
    let src = "fn f(x: (domain P, Int)) -> Int = 0\nprint(f((1, 2)))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].contains("E0105: `domain P` binds"), "{ds:#?}");
}

/// A supertrait's argument naming `Self` is the bounded type, not any type: `Same<Self>`
/// holds `x.same(x)` and refuses `x.same(5)` (R08.1.1).
#[test]
fn a_supertrait_naming_self_is_the_bounded_type() {
    let src = "trait Same<T>:\n    fn same(self, o: T) -> Int\ntrait Selfy: Same<Self>:\n    fn id(self) -> Int\n\
               struct P: v: Int\nimpl Same<P> for P:\n    fn same(self, o: P) -> Int = self.v + o.v\n\
               impl Selfy for P:\n    fn id(self) -> Int = self.v\nfn go<T: Selfy>(x: T) -> Int = x.same(x)\n\
               fn bad<T: Selfy>(x: T) -> Int = x.same(5)\nprint(go(P(1)))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(
        ds[0].contains("program:11:40: E0302: expected `T`, found `Int`"),
        "{ds:#?}"
    );
}

#[test]
fn a_lambda_of_the_wrong_arity_is_one_error() {
    let src = "let xs = [3, 1, 2]\nprint(xs.map((a, b) => a))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(
        ds[0].contains("E0303: this lambda takes 2 parameters"),
        "{ds:#?}"
    );
}

#[test]
fn a_test_over_a_value_with_no_such_member_is_one_error() {
    let ds: Vec<String> = diags("print(any(x > 1 for x in 5))\n")
        .iter()
        .map(|d| d.to_string())
        .collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(
        ds[0].contains("E0203: `Int` has no member `any`"),
        "{ds:#?}"
    );
}

/// A `move` lambda refused for its parameter count leaves the body around it as it was: a
/// later write to that body's own `var` is no write to a capture.
#[test]
fn a_refused_move_lambda_leaves_its_body_writable() {
    let src = "fn f():\n    var x = 0\n    let ps = [(1, 2, 3)]\n    \
               let q = ps.map(move (a, b) => a)\n    x += 1\n    print(x)\nf()\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].contains("this lambda takes 2 parameters"), "{ds:#?}");
}

/// A lambda passed to a call refused for its argument count is that call's error: its
/// parameters' types are not asked for as well.
#[test]
fn a_lambda_no_parameter_takes_says_nothing_more() {
    let src = "let ps = [(1, 2, 3)]\nps.each(move (a, b) => print(a))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].contains("E0303"), "{ds:#?}");
}

/// A `use` line cut short at its `.` says so once and loads nothing (scenario S19), a one-word
/// path is only an unknown module, and what an unclosed `(` cuts off is only that `(` (scenarios
/// S1, S6, S15).
#[test]
fn a_line_cut_short_says_one_thing() {
    for src in [
        "use std.\nprint(1)\n",
        "use std\nprint(1)\n",
        "var xs = [1]\nxs.push(2 *\n",
        "var xs = [1]\nxs.push(foo(\nxs.push(3)\n",
        "fn add(a: Int, b: List<\n    return a\n\nprint(add(1, []))\n",
    ] {
        let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
        assert_eq!(ds.len(), 1, "{src:?}: {ds:#?}");
    }
}

/// A spelling that names nothing is one error at its first use, labelling each later use
/// (scenario S4, check.md 6.3).
#[test]
fn a_name_that_names_nothing_labels_its_later_uses() {
    let src =
        "fn main():\n    var total = 0\n    tota += 1\n    print(tota)\n    print(tota + 1)\n";
    let ds = diags(src);
    assert_eq!(ds.len(), 1, "{ds:#?}");
    let also: Vec<&str> = ds[0].labels.iter().map(|l| l.message.as_str()).collect();
    assert_eq!(also, ["also used here", "also used here"], "{ds:#?}");
}

#[test]
fn a_partial_type_in_a_call_checks_the_prefix_and_infers_the_rest() {
    let decl = "enum Either<A, B> = Left(x: A) | Right(y: B)\n";
    let valid = format!("{decl}let v = Either<Int>.Right(\"ok\")\nprint(match v:\n    Left(x) => \"bad\"\n    Right(y) => y)\n");
    let program = compile(&valid, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(program.run("").output, "ok\n");
    let ds = diags(&format!("{decl}let v = Either<4>.Right(\"ok\")\n"));
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert!(ds[0].to_string().contains("E0302"), "{ds:?}");
}

/// A lazy min tree with a narrow upper bound used to give 11 from get and 10 from fold.
#[test]
fn adding_tags_requires_storage_closed_under_addition() {
    let values = "domain V = 1..=2\nlet a: [V]-10..=10 = [10, 0]\n";
    let runtime = "domain V = 1..=2\nlet n = read<Int>()\nlet a = read<[V]0..=n>()\n";
    let update = "var t = SegTree(min, a, act: add)\nt.apply(V(1)..=V(1), 1)\n\
                  print(t.get(V(1)), t.fold(V(1)..=V(1)))\n";
    for program in [
        format!("{values}{update}"),
        format!("{runtime}{update}"),
        format!("{values}var t = SegTree(max, a, act: assign_add)\n"),
        format!("{values}var t = SegTree(+, a, act: affine)\n"),
    ] {
        let ds = diags(&program);
        assert_eq!(ds.len(), 1, "{ds:#?}");
        let message = ds[0].to_string();
        assert!(
            message.contains("E0606") && message.contains("`Add`"),
            "{message}"
        );
        assert!(message.contains("read<[I]0..=n>()"), "{message}");
    }
}

#[test]
fn a_direct_add_bound_explains_which_type_to_use() {
    let ds = diags("fn plus<T: Add>(a: T, b: T) -> T = a + b\nprint(plus<0..=10>(10, 1))\n");
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(
        ds[0].to_string().contains("`Int` as the type argument"),
        "{ds:#?}"
    );
}

#[test]
fn equally_spelled_domains_explain_which_name_is_shadowed() {
    let outer = "domain K = 0..3\nlet x = K(1)\n";
    for (body, reason) in [
        ("fn f<K: Domain>(i: K) -> K = x", "type parameter"),
        (
            "fn f() -> Int:\n    domain K = 0..2\n    let y: K = x\n    y.ord",
            "different declarations",
        ),
        (
            "let mask = Subset<K>.single(x)\nfn f<K: Domain>(i: K) -> Subset<K> = mask",
            "type parameter",
        ),
        (
            "fn f() -> Int:\n    domain K = 0..2\n    let a = [K]0\n    a[x]",
            "different declarations",
        ),
    ] {
        let ds = diags(&format!("{outer}{body}\n"));
        assert_eq!(ds.len(), 1, "{ds:#?}");
        let text = ds[0].to_string();
        assert!(text.contains(reason), "{body}: {text}");
    }
}

#[test]
fn a_range_distinguishes_its_keys_from_the_whole_domain() {
    for (setup, help, replacement) in [
        (
            "domain K = 0..3\nlet arr = [K]0",
            "write `K.subsets`",
            "print(K.subsets.count)",
        ),
        (
            "let arr = [1, 2, 3]",
            "domain D = arr.keys",
            "domain D = arr.keys\nprint(D.subsets.count)",
        ),
    ] {
        let ds = diags(&format!("{setup}\nprint(arr.keys.subsets.count)\n"));
        assert_eq!(ds.len(), 1, "{ds:#?}");
        assert!(ds[0].to_string().contains(help), "{}", ds[0]);
        compile(
            &format!("{setup}\n{replacement}\n"),
            &Roots::std(),
            false,
            None,
            Checks::CHECKED,
        )
        .expect("suggestion compiles");
    }
}

#[test]
fn exporting_a_domain_does_not_retag_an_unrelated_array() {
    let src = "fn make(n: Int) -> (domain K, List<K>):
    domain K = 0..n
    domain J = 0..n
    let xs = [n] i => J(i)
    (K, xs.collect())
";
    let ds = diags(src);
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].to_string().contains('J'), "{}", ds[0]);
}

#[test]
fn boolean_output_names_the_answer_words_for_the_call() {
    for (call, expected) in [
        ("print(b)", "print(yes(b))"),
        ("write(b)", "write(yes(b))"),
        (r#"print("{b}")"#, "{yes(b)}"),
    ] {
        let src = format!("let b = 1 < 2\n{call}\n");
        let ds = diags(&src);
        assert_eq!(ds.len(), 1);
        assert!(ds[0].to_string().contains(expected), "{}", ds[0]);
        let fixed = format!("let b = 1 < 2\n{}\n", call.replace('b', "yes(b)"));
        compile(&fixed, &Roots::std(), false, None, Checks::CHECKED).expect("suggestion compiles");
    }
}

#[test]
fn a_repeated_variadic_label_is_one_error() {
    let src = "fn pack<T>(var ..xs: T) -> T = xs\nlet p = pack(xs: 1, y: 2, xs: 3)\n";
    let ds = diags(src);
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(
        ds[0].to_string().contains("`xs` is given twice"),
        "{}",
        ds[0]
    );
}

#[test]
fn a_broken_call_in_the_last_arm_leaves_no_unset_result() {
    let src = "fn broken(i: Int():\n    print(i)\n    if i > 0: print(i)\nlet x = read<Int>()\n";
    let arms = "repeat 2:\n    if x == 1: print(1)\n    elif x == 2: print(2)\n    elif x == 3: print(3)\n    else: broken(x)\n";
    let ds = diags(&format!("{src}{arms}"));
    assert!(ds.iter().all(|d| d.stage == Stage::Syntax), "{ds:?}");
}
