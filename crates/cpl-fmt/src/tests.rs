use super::*;

fn fmt(src: &str) -> String {
    let out = format(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let again = format(&out).unwrap_or_else(|e| panic!("second pass: {e}\n{out}"));
    assert_eq!(out, again, "formatting twice changed the result");
    out
}

#[test]
fn crate_is_named() {
    assert_eq!(NAME, "cpl-fmt");
}

/// The example in the README.
#[test]
fn formats_the_readme_example() {
    let src = "let a:[I]1..=1e9=read( )\nfor i in I :\n  best max=a[i]+1 // grow\n";
    let want = "let a: [I]1..=1e9 = read()\nfor i in I:\n    best max= a[i] + 1  // grow\n";
    assert_eq!(fmt(src), want);
}

#[test]
fn puts_one_space_around_binary_operators() {
    assert_eq!(
        fmt("let x=a+b*c-d/e%f\n"),
        "let x = a + b * c - d / e % f\n"
    );
    assert_eq!(fmt("x+=1\ny   <<=  2\n"), "x += 1\ny <<= 2\n");
    assert_eq!(
        fmt("if a<=b and c!=d or not e:\n  f()\n"),
        "if a <= b and c != d or not e:\n    f()\n"
    );
    assert_eq!(fmt("print(answer()??-1)\n"), "print(answer() ?? -1)\n");
}

#[test]
fn keeps_unary_operators_tight() {
    assert_eq!(fmt("let x = - 1\n"), "let x = -1\n");
    assert_eq!(fmt("let y = a - - b\n"), "let y = a - -b\n");
    assert_eq!(fmt("f( - x, ~ y)\n"), "f(-x, ~y)\n");
    assert_eq!(fmt("return -1\n"), "return -1\n");
    assert_eq!(fmt("let r = lo..=-5\n"), "let r = lo..=-5\n");
}

#[test]
fn formats_types_without_inner_spaces() {
    assert_eq!(
        fmt("let a : [ I ]1..=1e9=read( )\n"),
        "let a: [I]1..=1e9 = read()\n"
    );
    assert_eq!(
        fmt("var adj:[V]List<V> =[]\n"),
        "var adj: [V]List<V> = []\n"
    );
    assert_eq!(
        fmt("var best: [Spare]?Int = none\n"),
        "var best: [Spare]?Int = none\n"
    );
    assert_eq!(
        fmt("fn span(u: ?Bar,d: Int)->?(Int,Int):\n    return none\n"),
        "fn span(u: ?Bar, d: Int) -> ?(Int, Int):\n    return none\n"
    );
    assert_eq!(
        fmt("let m: Map<Int,List<Int>> = f::<Int>()\n"),
        "let m: Map<Int, List<Int>> = f::<Int>()\n"
    );
    assert_eq!(
        fmt("let a: [I]-100..=100 = read()\n"),
        "let a: [I]-100..=100 = read()\n"
    );
    assert_eq!(
        fmt("let d = a[i]-1\nlet e = a[i] -1\n"),
        "let d = a[i] - 1\nlet e = a[i] - 1\n"
    );
    assert_eq!(
        fmt("fn peel<D>(start: [D]Bool)->List<D>:\n    return []\n"),
        "fn peel<D>(start: [D]Bool) -> List<D>:\n    return []\n"
    );
}

#[test]
fn tells_a_comparison_from_a_generic() {
    assert_eq!(
        fmt("if a<b and c>d:\n    pass\n"),
        "if a < b and c > d:\n    pass\n"
    );
    assert_eq!(fmt("if N < M:\n    pass\n"), "if N < M:\n    pass\n");
    assert_eq!(fmt("let s: Set<V> = x\n"), "let s: Set<V> = x\n");
}

#[test]
fn breaks_a_long_signature_between_parameters_not_type_arguments() {
    let src = "struct V<S>(r: Int)\nstruct PersistentSegmentTreeWithLongName<D, T>:\n    var r: Int\n    pub fn set(mut self, v: V<PersistentSegmentTreeWithLongName<D, T>>, i: D, x: T) -> V<PersistentSegmentTreeWithLongName<D, T>>:\n        V<PersistentSegmentTreeWithLongName<D, T>>(r)\n";
    let out = fmt(src);
    assert!(
        out.contains("\n        v: V<PersistentSegmentTreeWithLongName<D, T>>,\n        i: D,\n"),
        "{out}"
    );
}

#[test]
fn keeps_table_and_type_brackets_apart() {
    assert_eq!(
        fmt("let order = [I] i => a[i]\n"),
        "let order = [I] i => a[i]\n"
    );
    assert_eq!(
        fmt("let t = [I, J] (i, j) => i.idx\n"),
        "let t = [I, J] (i, j) => i.idx\n"
    );
    assert_eq!(fmt("let x = fs[i](y)[0]\n"), "let x = fs[i](y)[0]\n");
}

#[test]
fn keeps_max_assignment_together() {
    assert_eq!(
        fmt("best max= max(right,left)+1\n"),
        "best max= max(right, left) + 1\n"
    );
    assert_eq!(fmt("best[c] min= b\n"), "best[c] min= b\n");
    assert_eq!(fmt("let max = 3\n"), "let max = 3\n");
}

#[test]
fn handles_calls_fields_ranges_and_postfix() {
    assert_eq!(fmt("print(t.0, o!.1)\n"), "print(t.0, o!.1)\n");
    assert_eq!(
        fmt("print( max( best ) ! , j . prev ! )\n"),
        "print(max(best)!, j.prev!)\n"
    );
    assert_eq!(
        fmt("for i in 0 .. n by 2:\n    a [ i ] . push( 1 )\n"),
        "for i in 0..n by 2:\n    a[i].push(1)\n"
    );
    assert_eq!(
        fmt("let s = xs[.. k] + xs[k ..]\n"),
        "let s = xs[..k] + xs[k..]\n"
    );
    assert_eq!(fmt("use  lib :: graph :: *\n"), "use lib::graph::*\n");
    assert_eq!(fmt("use std.seq.{ a,b }\n"), "use std.seq.{a, b}\n");
    assert_eq!(
        fmt("fn f() -> yields (v: Int, d: Int):\n    yield (v: 1, d: 2)\n"),
        "fn f() -> yields (v: Int, d: Int):\n    yield (v: 1, d: 2)\n"
    );
    assert_eq!(
        fmt("use std.seq.{a}\nlet x = {a: 1}\n"),
        "use std.seq.{a}\nlet x = { a: 1 }\n"
    );
    assert_eq!(
        fmt("if (a+b)>c: return (a,b)\n"),
        "if (a + b) > c: return (a, b)\n"
    );
}

#[test]
fn keeps_a_bang_in_typo_one_operator() {
    assert_eq!(fmt("print(s !in reach)\n"), "print(s !in reach)\n");
    assert_eq!(fmt("print(s!.len)\n"), "print(s!.len)\n");
}

#[test]
fn spaces_block_expressions_and_decorators() {
    assert_eq!(
        fmt("let lim = {let s = f(); s*2+1}\n"),
        "let lim = { let s = f(); s * 2 + 1 }\n"
    );
    assert_eq!(fmt("let e = {}\n"), "let e = {}\n");
    assert_eq!(
        fmt("@ memo\nfn f(x:Int)->Int=x\n"),
        "@memo\nfn f(x: Int) -> Int = x\n"
    );
    assert_eq!(
        fmt("@wire(\"?\")  @final fn ask(x: Int)\n"),
        "@wire(\"?\") @final fn ask(x: Int)\n"
    );
}

#[test]
fn indents_four_spaces_per_level() {
    let src = "fn f(n: Int) -> Int:\n  var s = 0\n  for i in 0..n:\n     if i % 2 == 0:\n        s += i\n  return s\n";
    let want = "fn f(n: Int) -> Int:\n    var s = 0\n    for i in 0..n:\n        if i % 2 == 0:\n            s += i\n    return s\n";
    assert_eq!(fmt(src), want);
}

#[test]
fn keeps_one_blank_line_and_ends_with_one_newline() {
    assert_eq!(
        fmt("\n\nlet a = 1\n\n\n\nlet b = 2   \nlet c = 3\n\n\n"),
        "let a = 1\n\nlet b = 2\nlet c = 3\n"
    );
    assert_eq!(fmt("let a = 1"), "let a = 1\n");
    assert_eq!(fmt(""), "");
    assert_eq!(fmt("\n\n"), "");
}

#[test]
fn keeps_comments_where_they_are() {
    let src = "// header\n\n//second\nlet a = 1 // why\nfn f():\n    // inside\n    g()\n    // last in block\n// top level\nh()\n// end\n";
    let want = "// header\n\n//second\nlet a = 1  // why\nfn f():\n    // inside\n    g()\n    // last in block\n// top level\nh()\n// end\n";
    assert_eq!(fmt(src), want);
}

#[test]
fn aligns_trailing_comments_of_consecutive_lines() {
    let src =
        "let n = read() // count\nlet total = 0 // sum so far\nlet z = 1\nlet w = 2 // alone\n";
    let want =
        "let n = read()  // count\nlet total = 0   // sum so far\nlet z = 1\nlet w = 2  // alone\n";
    assert_eq!(fmt(src), want);
}

/// fmt-corpus friction: aligning a comment never pushes its line past the
/// width. The group lines up at the column that keeps the most comments in
/// width; the rest keep two spaces.
#[test]
fn alignment_gives_way_to_the_width() {
    let src = "let order = [3, 1, 2].sorted(by: w => (w, desc(w)))  // by start, longest first
for s in [0, 3]:  // the circle twice, so a wire past n can hold the ones it wraps over
    print(s)
";
    assert_eq!(fmt(src), src);
    let src = "print(ans) // single value
print(a, b) // space-separated
print(arr) // space-separated elements on one line, and [D]Char prints contiguously, so pass sep
print(arr, sep: \"\\n\") // one element per line
let a_long_name_for_a_value = compute(the, arguments) // a comment past the width at any column, so it sets the column
";
    let want = "print(ans)                                             // single value
print(a, b)                                            // space-separated
print(arr)  // space-separated elements on one line, and [D]Char prints contiguously, so pass sep
print(arr, sep: \"\\n\")                                  // one element per line
let a_long_name_for_a_value = compute(the, arguments)  // a comment past the width at any column, so it sets the column
";
    assert_eq!(fmt(src), want);
    let src =
        "let other = if top == i: h[j] else: h[i]         // j−i and k−j when they sum to k−i, as shown now
if other == j - i or other == k - j: found += 1  // h[top] = k−i, so the other two are
";
    assert_eq!(fmt(src), src, "the width counts characters, not bytes");
}

#[test]
fn joins_a_bracket_that_fits_on_one_line() {
    let src = "let xs = [\n    1,\n    2,\n    3,\n]\nf(\n  a,\n  b\n)\n";
    assert_eq!(fmt(src), "let xs = [1, 2, 3]\nf(a, b)\n");
}

#[test]
fn keeps_the_comma_of_a_one_element_tuple() {
    assert_eq!(fmt("let t = (1,)\n"), "let t = (1,)\n");
    assert_eq!(fmt("let t = (1, 2,)\n"), "let t = (1, 2)\n");
}

#[test]
fn breaks_a_long_bracket_one_element_per_line() {
    let src = "fn solve(first_argument: Int, second_argument: List<Int>, third_argument: [V]List<V>, fourth: Int) -> Int:\n    return 0\n";
    let want = "fn solve(\n    first_argument: Int,\n    second_argument: List<Int>,\n    third_argument: [V]List<V>,\n    fourth: Int,\n) -> Int:\n    return 0\n";
    assert_eq!(fmt(src), want);
    for line in fmt(src).lines() {
        assert!(line.len() <= MAX_WIDTH);
    }
}

#[test]
fn breaks_a_comprehension_and_an_if_else_at_their_clauses() {
    let src = "let pairs = [(a.first_long_name, b.second_long_name) for a in some_list_name for b in another_list if a.key == b.key]\n";
    let want = "let pairs = [
    (a.first_long_name, b.second_long_name)
    for a in some_list_name
    for b in another_list
    if a.key == b.key
]
";
    assert_eq!(fmt(src), want, "a tuple inside a comprehension stays whole");

    let src = "print(if a_long_condition_name and another_long_condition_name: first_long_value_name + 1 else: second_long_value_name)\n";
    let want = "print(
    if a_long_condition_name and another_long_condition_name: first_long_value_name + 1
    else: second_long_value_name
)
";
    assert_eq!(fmt(src), want);

    let src = "fn plausible() -> Bool:
    all(not (if let x = digit[at[0, c]] and let y = digit[at[1, c]] and let z = digit[at[2, c]]: (x.ord + y.ord) % n != z.ord and (x.ord + y.ord + 1) % n != z.ord else: false) for c in Col)
";
    let out = fmt(src);
    assert!(out.lines().all(|l| l.len() <= 100), "{out}");
    assert!(out.contains("\n            else: false\n"), "{out}");
}

#[test]
fn a_block_if_in_nested_brackets_keeps_its_else_at_the_header() {
    // core-01/a-leave-inside-an-operand-is-rejected.cp: the `else:` took the
    // bracket count's depth, the body's, so it no longer closed the block.
    let src =
        "for i in 0..3:\n    print(i + (if i == 1:\n        continue\n    else:\n        i))\n";
    let want = "for i in 0..3:\n    print(i + (if i == 1:\n        continue\n    else:\n        i\n    ))\n";
    assert_eq!(fmt(src), want);
    let src = "let x = 1 + (if true:\n    5\nelse:\n    6)\n";
    assert_eq!(fmt(src), "let x = 1 + (if true:\n    5\nelse:\n    6\n)\n");
    let src = "f(\n    a,\n    (if x:\n        1\n    else:\n        2),\n)\n";
    let out = fmt(src);
    assert!(out.contains("\nelse:\n"), "{out}");
    // core-01/an-arm-of-a-whole-value-leaves.cp: a block inside braces
    // indents from its own header line, not the brace's.
    // corpus/problems/cco20p5/dream.cp: a group closed on its own line
    // before a block lambda is not the block's header.
    let src = "let s = f(q, mark: () => (\n    len: n,\n    s:,\n), undo: m =>\n    while n > m.len:\n        n -= 1\n    s = m.s,\n)\n";
    let out = fmt(src);
    assert_eq!(fmt(&out), out);
    assert!(
        out.contains("\n    while n > m.len:\n        n -= 1\n    s = m.s,\n"),
        "{out}"
    );
    let src = "fn blk(n: Int) -> Int:\n    let v = {\n        if n > 5:\n            return 99\n        n * 2\n    }\n    v\n";
    // ...and its closing brace stays on its own line, not `n * 2 }`.
    assert_eq!(fmt(src), src);
    let src = "let w = match i % 3:\n    0 => 0\n    _ => {\n        if i == 5:\n            break\n        i * 100\n    }\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn breaks_a_chain_at_its_operators_before_its_last_operand() {
    let src = "fn below(a: Int, b: Int, c: Int, d: Int) -> Int:
    sum(f(i) for i in 0..a) + sum(f(i + a) for i in 0..b) + sum(f(i + b) for i in 0..c) + sum(f(a + b + c + i) for i in 0..=d)
";
    let want = "fn below(a: Int, b: Int, c: Int, d: Int) -> Int:
    sum(f(i) for i in 0..a) +
        sum(f(i + a) for i in 0..b) +
        sum(f(i + b) for i in 0..c) +
        sum(f(a + b + c + i) for i in 0..=d)
";
    assert_eq!(fmt(src), want);

    let src = "if lo <= hi: print(\"The sheep at ({fixed(p.x, SCALE, 2)}, {fixed(p.y, SCALE, 2)}) might be eaten, at least.\")\n";
    let want = "if lo <= hi: print(
    \"The sheep at ({fixed(p.x, SCALE, 2)}, {fixed(p.y, SCALE, 2)}) might be eaten, at least.\"
)
";
    assert_eq!(
        fmt(src),
        want,
        "a header does not break before its inline body"
    );
}

#[test]
fn breaks_a_bound_if_expression_at_its_clauses() {
    let src = "let wrong_way = if last: \"a long message about what went wrong this way\" else: \"a long message about the other way\"\n";
    let want = "let wrong_way = if last: \"a long message about what went wrong this way\"
    else: \"a long message about the other way\"
";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn keeps_a_long_parameter_attribute_on_its_own_line() {
    let src = "fn count(
    self,
    @reject(when: T = Bool, \"`count()` counts every element, the falses too: the trues are `count(x => x)`\", code: E0303)
    p: T -> Bool = _ => true,
) -> Int = 0
";
    let want = "fn count(
    self,
    @reject(
        when: T = Bool,
        \"`count()` counts every element, the falses too: the trues are `count(x => x)`\",
        code: E0303,
    )
    p: T -> Bool = _ => true,
) -> Int = 0
";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn breaks_a_long_condition_before_its_inline_body() {
    let src = "for i in 0..3:
    if aaaaaaaaaaaaaaaaaaaaaaaaaaaaa(a, b) == bbbbbbbbbbbbbbbbbbb and min(a, b) <= q and q <= max(a, b) and min(b, a) <= q: on = true
";
    let want = "for i in 0..3:
    if aaaaaaaaaaaaaaaaaaaaaaaaaaaaa(a, b) == bbbbbbbbbbbbbbbbbbb and
            min(a, b) <= q and
            q <= max(a, b) and
            min(b, a) <= q: on = true
";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn keeps_the_rows_of_a_table() {
    let src = "let segs: [0..12]((Int, Int), (Int, Int)) = [
    ((2, 0), (2, 1)), ((2, 1), (2, 2)), ((1, 1), (2, 1)), ((1, 1), (2, 0)),
    ((1, 2), (2, 1)), ((0, 0), (2, 1)), ((0, 0), (1, 2)), ((0, 1), (1, 1)),
    ((0, 2), (1, 2)), ((1, 0), (2, 0)), ((0, 0), (0, 1)), ((0, 1), (0, 2)),
]
";
    assert_eq!(fmt(src), src);

    let src = "let cases = [(first_case_value, 1), (second_case_value, 2), (third_case_value, 3), (fourth, 4),
    (a, 5), (b, 6)]
";
    let want = "let cases = [
    (first_case_value, 1), (second_case_value, 2), (third_case_value, 3), (fourth, 4),
    (a, 5), (b, 6),
]
";
    assert_eq!(fmt(src), want, "a row joins the `[` line's elements");

    let src = "let cases = [
    (first_case_value, 1), (second_case_value, 2), (third_case_value, 3), (fourth_case_value, 4), (a, 5),
    (b, 6),
]
";
    let want = "let cases = [
    (first_case_value, 1), (second_case_value, 2), (third_case_value, 3), (fourth_case_value, 4),
    (a, 5),
    (b, 6),
]
";
    assert_eq!(fmt(src), want, "a row past the width is refilled");

    let src = "let names = [first_name_in_the_list, second_name_in_the_list, third_name_in_the_list, fourth_name_in_the_list]
";
    let want = "let names = [
    first_name_in_the_list,
    second_name_in_the_list,
    third_name_in_the_list,
    fourth_name_in_the_list,
]
";
    assert_eq!(fmt(src), want, "a list written on one line has no rows");

    let src = "fn mul(a: M2, b: M2) -> M2 = (
    dot(a.0, b.0, a.1, b.2, first_extra_argument), dot(a.0, b.1, a.1, b.3, second_extra_argument),
    dot(a.2, b.0, a.3, b.2), dot(a.2, b.1, a.3, b.3),
)
";
    assert_eq!(fmt(src), src, "a tuple keeps its rows");

    let src =
        "let made = make_table(first_argument_of_the_call, second_argument_of_the_call, third,
    fourth_argument_of_the_call)
";
    let want = "let made = make_table(
    first_argument_of_the_call,
    second_argument_of_the_call,
    third,
    fourth_argument_of_the_call,
)
";
    assert_eq!(fmt(src), want, "a call's arguments are not a table");
}

#[test]
fn breaks_nested_brackets_only_as_far_as_needed() {
    let src = "    let table = make_table(first_dimension_size, second_dimension_size, combine(left_operand_value, right_operand_value, extra_operand_value, more), 0)\n";
    let src = format!("fn f():\n{src}");
    let want = "fn f():\n    let table = make_table(\n        first_dimension_size,\n        second_dimension_size,\n        combine(left_operand_value, right_operand_value, extra_operand_value, more),\n        0,\n    )\n";
    assert_eq!(fmt(&src), want);
}

#[test]
fn does_not_add_a_comma_to_a_comprehension() {
    let src = "let total = sum(weight_of_edge[e] * multiplier_for_edge[e] + offset_for_edge[e] for e in edges if is_kept[e] and not is_removed[e])\n";
    let want = "let total = sum(\n    weight_of_edge[e] * multiplier_for_edge[e] + offset_for_edge[e]\n    for e in edges\n    if is_kept[e] and not is_removed[e]\n)\n";
    assert_eq!(fmt(src), want);
}

#[test]
fn breaks_a_long_operator_chain_after_its_loosest_operators() {
    let src = format!("let x = {}\n", ["long_name"; 14].join(" + "));
    let want = format!("let x = {} +\n", ["long_name"; 14].join(" +\n    "));
    let want = want.trim_end_matches(" +\n").to_string() + "\n";
    assert_eq!(fmt(&src), want);
    let src = "psum[(i + 1) * w + (j + 1)] = flat[i * c + j] + psum[(i + 1) * w + j] + psum[i * w + (j + 1)] - psum[i * w + j]\n";
    let want = "psum[(i + 1) * w + (j + 1)] = flat[i * c + j] +\n    psum[(i + 1) * w + j] +\n    psum[i * w + (j + 1)] -\n    psum[i * w + j]\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
    let src = format!(
        "if {} or ready:\n    go()\n",
        ["long_flag_name"; 5].join(" and ")
    );
    let want = format!(
        "if {} or\n        ready:\n    go()\n",
        ["long_flag_name"; 5].join(" and ")
    );
    assert_eq!(fmt(&src), want);
}

#[test]
fn breaks_a_long_condition_before_a_bracket_in_one_operand() {
    let src = include_str!("../../../spec/conformance/std-mod/log-inv-all.cp");
    let want = "// expect: ok, output \"YES\"\ntype M = Mod<7>\nlet e: List<M> = []\nprint(\n    yes(\n        M(3).sqrt() == None and\n            M(3).log(M(6)) == Some(3) and\n            M(3).log(M(1)) == Some(0) and\n            M(2).log(M(3)) == None and\n            M.inv_all([M(1), M(2), M(3)]) == [M(1), M(4), M(5)] and\n            M.inv_all(e) == []\n    )\n)\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn keeps_a_chain_whole_where_the_lexer_would_end_the_statement() {
    let long = ["long_flag_name"; 6].join(" and ");
    let src = format!(
        "let r = xs.first_some(b =>\n    if {long}:\n        Some(b)\n    else:\n        None\n)\n"
    );
    let out = fmt(&src);
    assert!(out.contains(&long), "{out}");
    assert_eq!(fmt(&out), out);
}

#[test]
fn keeps_comments_inside_brackets() {
    let src = "let xs = [\n    1, // one\n    // about two\n    2,\n    3 // three\n]\n";
    let want = "let xs = [\n    1,  // one\n    // about two\n    2,\n    3,  // three\n]\n";
    assert_eq!(fmt(src), want);
    let src = "f(a, // first\n  b)\n";
    assert_eq!(fmt(src), "f(\n    a,  // first\n    b,\n)\n");
    let src = "f(\n    a\n    // closing note\n)\n";
    assert_eq!(fmt(src), "f(\n    a\n    // closing note\n)\n");
}

#[test]
fn never_fuses_two_tokens() {
    assert_eq!(fmt("let x = a ? ? b\n"), "let x = a ? ?b\n");
    assert_eq!(fmt("let y = r \"s\"\n"), "let y = r \"s\"\n");
}

#[test]
fn a_generic_bracket_stays_tight_to_what_it_holds() {
    for src in [
        "var p = read<[V],>()\n",
        "pub fn h<:>(a: T) -> U64:\n    a\n",
        "let c = Comb<.>()\n",
    ] {
        let once = fmt(src);
        assert_eq!(fmt(&once), once, "{src:?}");
    }
}

#[test]
fn refuses_a_file_the_lexer_cannot_read() {
    let err = format("let x = f(1, 2\nlet y = 3\n").unwrap_err();
    assert!(
        matches!(err, FormatError::Lex(ref d) if d.len() == 1),
        "{err:?}"
    );
    assert!(matches!(format("if x:\n\ty\n"), Err(FormatError::Lex(_))));
    assert!(!is_formatted("let x = f(1, 2\n"));
}

#[test]
fn formats_code_the_parser_rejects() {
    assert_eq!(
        fmt("let (l, r) = read()   where l<=r\n"),
        "let (l, r) = read() where l <= r\n"
    );
    assert_eq!(fmt("x = = )\n"), "x = =)\n");
}

#[test]
fn is_formatted_agrees_with_format() {
    assert!(is_formatted("let x = 1\n"));
    assert!(!is_formatted("let x=1\n"));
}

/// Strip byte-offset `Span { start: ..., end: ... }` fields from `Debug` output
/// so two parsed ASTs can be compared for structural equivalence.
/// An item's tokens without layout, trivia or trailing commas: what the
/// formatter may not change.
fn significant(item: &cpl_syntax::SyntaxNode) -> String {
    use cpl_syntax::TokenKind as K;
    let tokens: Vec<_> = (item.tokens())
        .filter(|t| {
            !matches!(
                t.kind(),
                K::Whitespace
                    | K::Comment
                    | K::Newline
                    | K::Indent
                    | K::Dedent
                    | K::Skipped
                    | K::Eof
            )
        })
        .collect();
    let closes = |k: K| matches!(k, K::RParen | K::RBracket | K::RBrace);
    (tokens.iter().enumerate())
        .filter(|(i, t)| {
            !(t.kind() == K::Comma && tokens.get(i + 1).is_some_and(|n| closes(n.kind())))
        })
        .map(|(_, t)| t.text().to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every `.cp` program in the repository (corpus, cli cases, examples,
/// spec and std), at any depth: formatting keeps the tokens (checked inside
/// `format`), is stable, and leaves the parsed AST unchanged.
#[test]
fn formats_the_whole_corpus() {
    fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|e| e == "cp") {
                files.push(path);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in [
        "corpus/problems",
        "corpus/lib",
        "crates/cpl-cli/tests/cases",
        "examples",
        "spec",
        "std",
    ] {
        walk(&root.join(dir), &mut files);
    }
    assert!(
        files.len() >= 1000,
        "found only {} corpus files",
        files.len()
    );
    let mut formatted = 0;
    for file in &files {
        let src = std::fs::read_to_string(file).unwrap();
        let out = match format(&src) {
            Ok(out) => out,
            Err(FormatError::Lex(_)) => continue,
            Err(e) => panic!("{}: {e}", file.display()),
        };
        formatted += 1;
        assert_eq!(
            format(&out).as_ref(),
            Ok(&out),
            "{} is not stable",
            file.display()
        );
        let p_src = cpl_syntax::parse(&src);
        let p_out = cpl_syntax::parse(&out);
        assert_eq!(
            p_src.diagnostics.len(),
            p_out.diagnostics.len(),
            "{}: the parser reads it differently",
            file.display()
        );
        if p_src.diagnostics.is_empty() {
            // The same items, except that each run of `use` items may be
            // reordered.
            let ast = |p: &cpl_syntax::SyntaxFile| {
                let mut items: Vec<String> = p.items().map(|item| significant(&item)).collect();
                let is_use = |s: &String| s.starts_with("use ");
                let mut i = 0;
                while i < items.len() {
                    let j = i + items[i..].iter().take_while(|s| is_use(s)).count();
                    items[i..j].sort();
                    i = j.max(i + 1);
                }
                items
            };
            assert_eq!(
                ast(&p_src),
                ast(&p_out),
                "{}: formatting changed the parsed AST",
                file.display()
            );
        }
        for line in out.lines() {
            assert_eq!(line, line.trim_end(), "{}", file.display());
        }
    }
    assert!(formatted >= 1000, "only {formatted} files formatted");
}

mod cli {
    use crate::cli::run;
    use std::path::PathBuf;

    /// A fresh directory under the system's temporary one.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cpl-fmt-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fmt(args: &[&str]) -> (u8, String, String) {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(&args, &mut out, &mut err);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn json_needs_a_printer_and_reports_named_files() {
        let dir = scratch("json");
        let file = dir.join("a.cp");
        std::fs::write(&file, "let x=1\n").unwrap();
        let path = file.to_str().unwrap().to_string();
        let (code, _, err) = fmt(&["--json", &path]);
        assert_eq!(code, 2, "{err}");
        let printer = |files: &[crate::cli::FileReport]| {
            files
                .iter()
                .map(|f| format!("{} {}", f.path, f.changed))
                .collect::<String>()
        };
        let args = ["--check".to_string(), "--json".to_string(), path.clone()];
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = crate::cli::run_with(&args, &mut out, &mut err, Some(&printer));
        let (out, err) = (
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        );
        assert_eq!(
            (code, out.trim()),
            (1, format!("{path} true").as_str()),
            "{err}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "let x=1\n");
    }

    #[test]
    fn rewrites_files_under_a_directory() {
        let dir = scratch("rewrite");
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("a.cp"), "let x=1\n").unwrap();
        std::fs::write(dir.join("lib/b.cp"), "let y = 2\n").unwrap();
        std::fs::write(dir.join("target/c.cp"), "let z=3\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "let w=4\n").unwrap();

        let (code, out, err) = fmt(&[dir.to_str().unwrap()]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("formatted") && out.contains("a.cp"), "{out}");
        assert!(!out.contains("b.cp"), "{out}");
        assert!(err.contains("2 files checked, 1 changed"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.cp")).unwrap(),
            "let x = 1\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("target/c.cp")).unwrap(),
            "let z=3\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("notes.txt")).unwrap(),
            "let w=4\n"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn check_lists_files_and_changes_nothing() {
        let dir = scratch("check");
        let file = dir.join("a.cp");
        std::fs::write(&file, "let x=1\n").unwrap();

        let (code, out, err) = fmt(&["--check", file.to_str().unwrap()]);
        assert_eq!(code, 1);
        assert!(out.starts_with("would reformat "), "{out}");
        assert!(err.contains("1 file checked, 1 would change"), "{err}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "let x=1\n");

        std::fs::write(&file, "let x = 1\n").unwrap();
        let (code, out, _) = fmt(&["--check", file.to_str().unwrap()]);
        assert_eq!((code, out.as_str()), (0, ""));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reports_a_file_it_cannot_format_and_goes_on() {
        let dir = scratch("broken");
        std::fs::write(dir.join("a.cp"), "let x = f(1\n").unwrap();
        std::fs::write(dir.join("b.cp"), "let y=2\n").unwrap();

        let (code, _, err) = fmt(&[dir.to_str().unwrap()]);
        assert_eq!(code, 1);
        assert!(err.contains("a.cp: not formatted"), "{err}");
        assert!(err.contains("1 not formatted"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.cp")).unwrap(),
            "let x = f(1\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("b.cp")).unwrap(),
            "let y = 2\n"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_unknown_options_and_missing_files() {
        let (code, _, err) = fmt(&["--fast"]);
        assert_eq!(code, 2);
        assert!(
            err.contains("cpl: `fmt` has no option `--fast`; `cpl fmt --help` lists them"),
            "{err}"
        );
        let (code, _, err) = fmt(&["/no/such/file.cp"]);
        assert_eq!(code, 1);
        assert!(err.contains("can't read /no/such/file.cp"), "{err}");
        let (code, out, _) = fmt(&["--help"]);
        assert_eq!(code, 0);
        assert!(out.starts_with("usage: cpl fmt"), "{out}");
    }
}

#[test]
fn keeps_an_inner_attribute_tight() {
    assert_eq!(fmt("@! multitest\nprint(1)\n"), "@!multitest\nprint(1)\n");
    assert_eq!(fmt("@!multitest\nprint(1)\n"), "@!multitest\nprint(1)\n");
    assert_eq!(
        fmt("@! interactive\n@!multitest\nprint(1)\n"),
        "@!interactive\n@!multitest\nprint(1)\n"
    );
    assert_eq!(
        fmt("@ memo\nfn f(n: Int) -> Int = n\n"),
        "@memo\nfn f(n: Int) -> Int = n\n"
    );
    assert_eq!(fmt("let y = o ! + 1\n"), "let y = o! + 1\n");
}

#[test]
fn formats_indented_lambda_blocks() {
    let src = "let lv = [0..=s, 0..n] (i, j) =>\n  let miss = if j > 0: a else: b\n  p * lv[i, j] + miss\nxs.sort(by: x =>\n  let d = x % 10\n  d\n)\n";
    let want = "let lv = [0..=s, 0..n] (i, j) =>\n    let miss = if j > 0: a else: b\n    p * lv[i, j] + miss\nxs.sort(by: x =>\n    let d = x % 10\n    d\n)\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn formats_trailing_binary_operator_continuations() {
    let src = "if a == 1 and\n    b == 2:\n    f()\n";
    assert_eq!(fmt(src), "if a == 1 and b == 2:\n    f()\n");

    let with_comment = "if a == 1 and  // check\n    b == 2:\n    f()\n";
    assert_eq!(fmt(with_comment), with_comment);
}

#[test]
fn keeps_a_leading_operator_continuation_after_a_comment_line() {
    let src = "let b = a\n    // note\n    - 3\nprint(b)\n";
    assert_eq!(fmt(src), src);
    let nested =
        "fn f(a: Int) -> Int:\n    let b = a\n        // note\n        - 3\n    return b\n";
    assert_eq!(fmt(nested), nested);
}

#[test]
fn formats_punned_named_args_and_records() {
    let src = "let s = State(moves : , cost : , step : )\nlet r = (val : , prev : )\n";
    let want = "let s = State(moves:, cost:, step:)\nlet r = (val:, prev:)\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn keeps_an_argument_after_a_block_lambda_outside_the_block() {
    let src = "let t = f(x =>\n    let y = x\n    y\n, 3)\n";
    assert_eq!(format(src).unwrap(), src);
}

#[test]
fn formats_loop_else() {
    let src = "for x in xs:\n  if x == 0:\n    break\nelse:\n  print(-1)\n";
    let want = "for x in xs:\n    if x == 0:\n        break\nelse:\n    print(-1)\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn formats_context_with_and_fn_uses() {
    let src = "context opt:\n  k: Int = 2\nfn pick() -> Int uses opt = opt.k\nwith io(base: 1)\nwith io(sep: \",\"):\n  print(pick())\n";
    let want = "context opt:\n    k: Int = 2\nfn pick() -> Int uses opt = opt.k\nwith io(base: 1)\nwith io(sep: \",\"):\n    print(pick())\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn keeps_the_c_spellings_the_parser_explains_tight() {
    // The parser explains `&&`, `||` and `..<` only when their halves
    // touch, and `!x` only before a value; spacing them apart would change
    // the error (crates/cpl-cli/tests/fixes/c_operators.cp).
    for src in [
        "if n > 1 && ok:\n    x\n",
        "if !ok || n == 5:\n    x\n",
        "for i in 0..<n:\n    x\n",
    ] {
        assert_eq!(fmt(src), src);
    }
    assert_eq!(fmt("if n>1&&ok:\n    x\n"), "if n > 1 && ok:\n    x\n");
    assert_eq!(
        fmt("let a = f(!x, y!)\nlet b = a! + 1\n"),
        "let a = f(!x, y!)\nlet b = a! + 1\n"
    );
}

#[test]
fn spaces_impl_generics_lends_and_without_like_the_spec() {
    assert_eq!(
        fmt("impl<T: Total> Total for ?T:\n    x\n"),
        "impl<T: Total> Total for ?T:\n    x\n"
    );
    assert_eq!(
        fmt("fn f(a: X, b: X) -> lends (a) X = b\n"),
        "fn f(a: X, b: X) -> lends(a) X = b\n"
    );
    let bound = "pub fn tally<S: Seq<T>, T, K: Hash + Eq + Clone>(self: S, by: T -> lends K = x => x) -> Counter<K, Int>:\n    todo\n";
    assert_eq!(
        fmt(bound),
        "pub fn tally<S: Seq<T>, T, K: Hash + Eq + Clone>(\n    self: S,\n    by: T -> lends K = x => x,\n) -> Counter<K, Int>:\n    todo\n"
    );
    let walk = "trait T<K, V>:\n    fn items(self) -> yields lends(self) (K, V)\n";
    assert_eq!(fmt(walk), walk);
    assert_eq!(
        fmt("fn f(self) -> lends(self)(k: K, v: V) = x\n"),
        "fn f(self) -> lends(self) (k: K, v: V) = x\n"
    );
    assert_eq!(
        fmt("fn s<R: (u: Int, ..)>(r: R) -> (..R without(u)) = (..r without(u))\n"),
        "fn s<R: (u: Int, ..)>(r: R) -> (..R without (u)) = (..r without (u))\n"
    );
    assert_eq!(fmt("let k = without(3)\n"), "let k = without(3)\n");
}

#[test]
fn spaces_shorthands_reads_and_member_keywords_like_the_spec() {
    let cases = [
        (
            "let e = es.sorted(by:.len)\n",
            "let e = es.sorted(by: .len)\n",
        ),
        ("let f = _ =>.empty\n", "let f = _ => .empty\n"),
        ("let g = f(.x)\n", "let g = f(.x)\n"),
        (
            "let (n, k) = read (Int, Int)\n",
            "let (n, k) = read (Int, Int)\n",
        ),
        ("let n = read(1..=5000)\n", "let n = read(1..=5000)\n"),
        ("let a = read[n]Int\n", "let a = read [n]Int\n"),
        ("let a = read()\n", "let a = read()\n"),
        ("let a = self.read(x)\n", "let a = self.read(x)\n"),
        ("fn read(x: Int) = x\n", "fn read(x: Int) = x\n"),
        ("let x = sat.var () + 1\n", "let x = sat.var() + 1\n"),
        ("print(- - 4, 5 - -3)\n", "print(- -4, 5 - -3)\n"),
        ("var b: ?? Int = none\n", "var b: ??Int = none\n"),
        ("let c = a ?? b\n", "let c = a ?? b\n"),
        ("print((s !in reach).int)\n", "print((s !in reach).int)\n"),
        ("out.push(f\"{x} \")\n", "out.push(f\"{x} \")\n"),
    ];
    for (src, want) in cases {
        assert_eq!(fmt(src), want, "{src:?}");
    }
}

#[test]
fn sorts_a_run_of_use_lines_std_first() {
    let src = "use lib.flow as fl\nuse std.segtree\nuse std.graph.{dijkstra, Paths}\nuse lib.treap\nprint(1)\n";
    let want = "use std.graph.{dijkstra, Paths}\nuse std.segtree\nuse lib.flow as fl\nuse lib.treap\nprint(1)\n";
    assert_eq!(fmt(src), want);
}

/// Each run of `use` lines is sorted on its own, wherever it starts.
/// Rule: `lints/R22`, handbook/guidelines/lints-checklist.md#r22-formatting-is-idempotent-and-keeps-meaning.
#[test]
fn sorts_each_run_of_use_lines_where_it_is() {
    let src = "let n = 1\nuse std.seq\nuse lib.a\nuse std.dsu\nprint(n)\nuse std.tree\nuse lib.b\nuse std.bag\nprint(2)\n";
    let want = "let n = 1\nuse std.dsu\nuse std.seq\nuse lib.a\nprint(n)\nuse std.bag\nuse std.tree\nuse lib.b\nprint(2)\n";
    assert_eq!(fmt(src), want);
}

/// A `use` with nothing after it is left for the parser to report.
#[test]
fn a_bare_use_line_is_not_sorted() {
    let _ = format("use\nuse std.seq\n");
}

/// The check after sorting refuses a result that changed a line, and its
/// error says what went wrong.
#[test]
fn sorting_that_changes_a_line_is_refused() {
    let err =
        crate::imports::verify("use std.b\nuse std.a\n", "use std.a\nuse std.c\n").unwrap_err();
    assert!(err.to_string().contains("use"), "{err}");
}

#[test]
fn keeps_use_groups_and_trailing_comments() {
    let src = "use std.seq  // sort\nuse std.dsu\n\nuse lib.b\n// local\nuse lib.a\n";
    let want = "use std.dsu\nuse std.seq  // sort\n\nuse lib.b\n// local\nuse lib.a\n";
    assert_eq!(fmt(src), want);
}

#[test]
fn leaves_a_run_with_a_multi_line_use_alone() {
    let src = "use std.seq\nuse std.graph.{\n    long_function_name_0,\n    long_function_name_1,\n    long_function_name_2,\n    long_function_name_3,\n    long_function_name_4,\n    long_function_name_5,\n}\nuse std.dsu\n";
    let out = fmt(src);
    assert!(out.starts_with("use std.seq\n"), "{out}");
    assert!(out.ends_with("use std.dsu\n"), "{out}");
}

#[test]
fn sorts_use_lines_inside_a_block() {
    let src = "fn f():\n    use std.seq\n    use std.dsu\n    print(1)\n";
    let want = "fn f():\n    use std.dsu\n    use std.seq\n    print(1)\n";
    assert_eq!(fmt(src), want);
}

#[test]
fn cp_toml_sets_the_indent_and_line_widths() {
    let (style, errors) = Style::from_toml(
        "[lints]\nindent_width = 9\n\n[fmt]\nindent_width = 2  # narrow\nline_width = 60\n",
    );
    assert_eq!(errors, []);
    assert_eq!(
        style,
        Style {
            indent: 2,
            line_width: 60
        }
    );
    let (style, errors) =
        Style::from_toml("[fmt]\nindent_width = 1\ntabs = true\nline_width = 80\n");
    let lines: Vec<usize> = errors.iter().map(|e| e.line).collect();
    assert_eq!(lines, [2, 3]);
    assert_eq!(
        errors[0].to_string(),
        "line 2: `indent_width` is a number from 2 to 8, not `1`"
    );
    // The good line still applies.
    assert_eq!(style.line_width, 80);
    assert_eq!(style.indent, INDENT);
}

#[test]
fn a_style_changes_only_the_widths() {
    let src = "fn f(a: Int) -> Int:\n    if a > 0:\n        return g(alpha_value_one, beta_value_two, gamma_value_three)\n    a\n";
    let narrow = Style {
        indent: 2,
        line_width: 40,
    };
    let out = format_with(src, &narrow).unwrap();
    assert_eq!(
        out,
        "fn f(a: Int) -> Int:\n  if a > 0:\n    return g(\n      alpha_value_one,\n      beta_value_two,\n      gamma_value_three,\n    )\n  a\n"
    );
    assert_eq!(format_with(&out, &narrow).unwrap(), out);
    // Back to the default style gives the default layout.
    assert_eq!(format(&out).unwrap(), fmt(src));
    assert!(cpl_syntax::parse(&out).diagnostics.is_empty());
}

#[test]
fn keeps_crlf_line_endings_of_a_windows_checkout() {
    let out = fmt("let  x=1\r\nfn f():\r\n    return  x\r\nprint( f() )\r\n");
    assert_eq!(
        out,
        "let x = 1\r\nfn f():\r\n    return x\r\nprint(f())\r\n"
    );
    assert!(crate::is_formatted(&out));
    // Mixed endings are not a Windows checkout: they become LF.
    assert_eq!(fmt("let  x=1\r\nprint( x )\n"), "let x = 1\nprint(x)\n");
}

/// A long chain breaks after its loosest operator only, for each pair of
/// neighbouring binding strengths from `??` down to `+` against `*`.
/// Rule: `lints/R22`, handbook/guidelines/lints-checklist.md#r22-formatting-is-idempotent-and-keeps-meaning.
#[test]
fn a_long_chain_breaks_after_its_loosest_operator() {
    let narrow = Style {
        indent: 4,
        line_width: 40,
    };
    let levels = ["or", "and", "??", "==", "|", "^", "&", "<<", "+", "*"];
    for pair in levels.windows(2) {
        let (loose, tight) = (pair[0], pair[1]);
        let src = format!(
            "let r = alpha_one1 {tight} beta_two22 {loose} gamma_three {tight} delta_four\n"
        );
        let out = format_with(&src, &narrow).unwrap_or_else(|e| panic!("{e}\n{src}"));
        let ends: Vec<&str> = out
            .lines()
            .filter_map(|l| l.trim_end().rsplit(' ').next())
            .collect();
        assert_eq!(
            ends.iter().filter(|e| **e == loose).count(),
            1,
            "`{loose}` against `{tight}`:\n{out}"
        );
        assert!(
            !ends.contains(&tight),
            "`{loose}` against `{tight}`:\n{out}"
        );
        assert_eq!(format_with(&out, &narrow).unwrap(), out);
    }
}

/// A comment anywhere inside a bracket, however deep, keeps every bracket
/// around it open, and stays where it was written.
/// Rule: `lints/R22`, handbook/guidelines/lints-checklist.md#r22-formatting-is-idempotent-and-keeps-meaning.
#[test]
fn a_comment_deep_in_brackets_keeps_them_open() {
    for src in [
        "let x = f(g(1,  // one\n2), 3)\n",
        "let x = f(g(1,\n// two\n2), 3)\n",
        "let x = f(g(h(1),  // three\n2), 3)\n",
        "let x = f(g(  // four\n1, 2), 3)\n",
        "let x = f(1,\n// five\n[2], 3)\n",
        "let x = f(1,\n// six\n(2 + 1), 3)\n",
    ] {
        let out = fmt(src);
        let comment = src.split("//").nth(1).unwrap().split('\n').next().unwrap();
        assert!(
            out.contains(&format!("//{comment}")),
            "{src:?} lost its comment:\n{out}"
        );
        assert!(
            out.lines().next().unwrap().trim_end().ends_with("f("),
            "{src:?} put the outer call on one line:\n{out}"
        );
    }
}

/// Spacing decided by a token's role (sign, generic, `!in`, `?`, member,
/// word operator) comes back the same when every gap is widened.
/// Rule: `lints/R22`.
#[test]
fn spacing_by_role_survives_widened_gaps() {
    for line in [
        "let x = 1 - - - 2",
        "var b: [0..3]-5..=5 = 0",
        "let z = 3 !in xs",
        "let t: ?Int = none",
        "let u = a ?b",
        "fn f<T>(x: T) -> T: x",
        "let p = read<(Int, Int)>()",
        "let q = f<[Int]>(xs)",
        "let r: Map<Int, List<Int>> = Map()",
        "let s = a < (b) > c",
        "let v = a < b and c > (d)",
        "let e = {}",
        "let g = [I] i => i.idx",
        "let h = [i for i in 0..n by 2]",
        "let k = t.0 + a.b",
        "let m = x if c else y",
        "let o = -(-x)",
        "let o3 = f<Int>(3) + g < h",
        "let y = 1 -- -2",
        "let y2 = 1 - - -2",
        "let u = f(x)?",
        "let t: List<?Int> = []",
        "let t2: [?Int]Int = 0",
    ] {
        let src = format!("{line}\n");
        assert_eq!(fmt(&src), src, "not canonical: {line}");
        let wide = src.replace(' ', "  ");
        assert_eq!(fmt(&wide), src, "widened: {wide}");
    }
}

/// A sign after a type, a sign after a sign, a `!` that is not `!in`, and
/// a `<` that opens the file each get the spacing their role asks for.
/// Rule: `lints/R22`.
#[test]
fn spacing_by_role_from_misspaced_input() {
    for (src, want) in [
        ("var b: [ 3 ]-5..=5 = 0", "var b: [3]-5..=5 = 0"),
        ("let x = 1 - + - 2", "let x = 1 - +-2"),
        ("let w = a !b", "let w = a! b"),
        ("<a", "< a"),
    ] {
        assert_eq!(fmt(&format!("{src}\n")), format!("{want}\n"), "{src}");
    }
}

/// Each line is the shape one role decision in `spacing.rs` exists for:
/// a tight `?` opening a type, a spaced `[V]? T`, a `-` after a list, an
/// uppercase `N < b`, comparisons after a closed generic, a tight `>>`, an
/// assignment after an index, an open range before a word operator, a
/// record's braces and a negative argument. Rule: `lints/R22`.
#[test]
fn counts_the_added_trailing_comma_against_the_width() {
    // cf2183h: the `solve:` line fit at 100 columns, then got its comma.
    let src = "print(aliens(k, solve: (pen: I128) => monge_path([0] + (st..=n).collect(), cost: (j, i) => cost(j, i) + pen)))\n";
    let once = fmt(src);
    assert_eq!(fmt(&once), once);
    assert!(once.lines().all(|l| l.len() <= 100), "{once}");
}

#[test]
fn spaces_each_role_as_written() {
    for (src, want) in [
        (
            "let p: (?Int, Int) = (None, 1)",
            "let p: (?Int, Int) = (None, 1)",
        ),
        ("let t: [V]? Int = x", "let t: [V]? Int = x"),
        ("print([1]- b)", "print([1] - b)"),
        ("print(N< b)", "print(N < b)"),
        ("let v: List<Int> = f(n>0)", "let v: List<Int> = f(n > 0)"),
        (
            "let m: Map<Int, List<Int>> = f(n>0)",
            "let m: Map<Int, List<Int>> = f(n > 0)",
        ),
        ("print(n>>1)", "print(n >> 1)"),
        ("a[0]= 1", "a[0] = 1"),
        ("if x in 3.. and y: print(1)", "if x in 3.. and y: print(1)"),
        ("let r = {x: 1}", "let r = { x: 1 }"),
        ("print(a,-1)", "print(a, -1)"),
        ("y = a[0]if c else d", "y = a[0] if c else d"),
        ("y = a[0]and b", "y = a[0] and b"),
    ] {
        assert_eq!(fmt(&format!("{src}\n")), format!("{want}\n"), "{src}");
    }
}

/// Layouts the line breaker and comment placement own: an operator chain
/// and a broken condition inside blocks, a comma closing a block inside a
/// call, own-line comments after nested blocks, aligned trailing comments,
/// trailing commas kept or dropped, joined short lines, a call broken at
/// two depths, and chains whose prefix `-` and `not` are not cut points. Rule: `lints/R22`.
#[test]
fn lays_out_blocks_breaks_and_comments() {
    for (src, want) in [
        ("fn f(a: Int, b: Int) -> Bool:\n    return aaaaaaaaaaaaaaaaaaaa + bbbbbbbbbbbbbbbbbbbbbbbb + cccccccccccccccccccccccc + dddddddddddddddddddddd + eeeeeeeeeeeeeeeee\n", "fn f(a: Int, b: Int) -> Bool:\n    return aaaaaaaaaaaaaaaaaaaa +\n        bbbbbbbbbbbbbbbbbbbbbbbb +\n        cccccccccccccccccccccccc +\n        dddddddddddddddddddddd +\n        eeeeeeeeeeeeeeeee\n"),
        ("if x:\n    if aaaaaaaaaaaaaaaaaaaaaa and f(bbbbbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccccccccc) and ddddddddddddddddddddddd > 0:\n        print(1)\n", "if x:\n    if aaaaaaaaaaaaaaaaaaaaaa and\n            f(bbbbbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccccccccc) and\n            ddddddddddddddddddddddd > 0:\n        print(1)\n"),
        ("let g = f(x =>\n    x + 1,\n)\nprint(h(a, match x:\n    1 => 2\n    _ => 3,\n))\n", "let g = f(x =>\n    x + 1,\n)\nprint(h(a, match x:\n        1 => 2\n        _ => 3,\n))\n"),
        ("if a:\n    if b:\n        print(1)\n    // inner\n        // deep\n// top\nprint(2)\n", "if a:\n    if b:\n        print(1)\n    // inner\n        // deep\n// top\nprint(2)\n"),
        ("let a = 1  // one\nlet bb = 22   // two\nlet ccc = 333 // three\n", "let a = 1      // one\nlet bb = 22    // two\nlet ccc = 333  // three\n"),
        ("let a = [1, 2,]\nlet t = (1,)\nlet u = [1,]\n", "let a = [1, 2]\nlet t = (1,)\nlet u = [1,]\n"),
        ("let a = [\n    1,\n    2\n]\nlet x = aaaa +\n    bbbb\n", "let a = [1, 2]\nlet x = aaaa + bbbb\n"),
        ("let v = some_function_name(argument_number_one, argument_number_two, argument_number_three, argument_four)\nif x:\n    let w = some_function_name(argument_number_one, argument_number_two, argument_number_three, arg_4)\n", "let v = some_function_name(\n    argument_number_one,\n    argument_number_two,\n    argument_number_three,\n    argument_four,\n)\nif x:\n    let w = some_function_name(\n        argument_number_one,\n        argument_number_two,\n        argument_number_three,\n        arg_4,\n    )\n"),
        ("if x:\n    let y = aaaaaaaaaaaaaaaaaaaaaaaaa * -bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb + ccccccccccccccccccccccccccccccccccccc * -ddddddddd\n", "if x:\n    let y = aaaaaaaaaaaaaaaaaaaaaaaaa * -bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb +\n        ccccccccccccccccccccccccccccccccccccc * -ddddddddd\n"),
        ("if x:\n    let y = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa and not bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb or not ccccccccccccccccccccccccccccc\n", "if x:\n    let y = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa and not bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb or\n        not ccccccccccccccccccccccccccccc\n"),
        ("if x:\n    if ffffffffffff(bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccccccccccccccc) == not ddddddddddddddddddd:\n        print(1)\n", "if x:\n    if ffffffffffff(\n        bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb,\n        cccccccccccccccccccccccccccccccc,\n    ) == not ddddddddddddddddddd:\n        print(1)\n"),
        ("if x:\n    if ffffffffffff(bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccccccccccccccc) - -ddddddddddddddddddddddd:\n        print(1)\n", "if x:\n    if ffffffffffff(\n        bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb,\n        cccccccccccccccccccccccccccccccc,\n    ) - -ddddddddddddddddddddddd:\n        print(1)\n"),
        ("if x:\n    let y = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa +\n        bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n    let z = f(aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) +\n        g(x)\n", "if x:\n    let y = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa +\n        bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n    let z = f(\n        aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n    ) + g(x)\n"),
    ] {
        assert_eq!(fmt(src), want, "{src}");
    }
}

#[test]
fn a_comment_opens_its_own_bracket_not_the_widest_one() {
    let src = "f(aaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbb)(x, // why\n    y)\nprint(1) // done\n";
    assert_eq!(
        fmt(src),
        "f(aaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbb)(\n    x,  // why\n    y,\n)\nprint(1)  // done\n"
    );
}

#[test]
fn a_named_compound_assignment_keeps_its_name_on_the_eq() {
    assert_eq!(fmt("m[4] longer= 2\n"), "m[4] longer= 2\n");
    assert_eq!(fmt("x longer=y\n"), "x longer= y\n");
    assert_eq!(fmt("let x=1\n"), "let x = 1\n");
}

#[test]
fn keeps_the_space_of_a_move_closure() {
    let src = "let f = move (x: Int) => x + 1\nlet g = s.move(r)\n";
    assert_eq!(fmt(src), src);
}

/// A declaration too long for its line opens its parameters when its body
/// then fits after them, and breaks at an operator rather than open a
/// bracket in the first operand.
#[test]
fn breaks_a_long_declaration_outside_its_body() {
    let src = "    law composes_in_place(f: F, g: F, a: T) where T: Eq = apply(self.composed_in(f, g), a, 1) == apply(compose(f, g), a, 1)\n";
    let want = "    law composes_in_place(\n        f: F,\n        g: F,\n        a: T,\n    ) where T: Eq = apply(self.composed_in(f, g), a, 1) == apply(compose(f, g), a, 1)\n";
    assert_eq!(fmt(src), want);
    let src = "    let same_either_way = apply(self.composed_in(first, second), a, 1) == apply(compose(first, second), a, 1)\n";
    let want = "    let same_either_way = apply(self.composed_in(first, second), a, 1) ==\n        apply(compose(first, second), a, 1)\n";
    assert_eq!(fmt(src), want);
    let src = "fn better(self, i: Int, j: Int) -> Int = if before(values[keys.nth(j)], values[keys.nth(i)]): j else: i\n";
    let want = "fn better(self, i: Int, j: Int) -> Int = if before(values[keys.nth(j)], values[keys.nth(i)]): j\n    else: i\n";
    assert_eq!(fmt(src), want);
    let src = "pub fn period<S: Indexed<K, T>, K, T: Eq>(s: S) -> Int = if s.is_empty: 0 else: s.len - failure_lengths(s).last!\n";
    let want = "pub fn period<S: Indexed<K, T>, K, T: Eq>(s: S) -> Int = if s.is_empty: 0\n    else: s.len - failure_lengths(s).last!\n";
    assert_eq!(fmt(src), want);
    let src = "pub fn resized<S: Indexed<D, T>, D: Domain, T>(self: S, n: Len, fill: T) -> List<T> where T: Clone = [if i < self.len: self.nth(i).clone() else: fill.clone() for i in 0..n]\n";
    let out = fmt(src);
    assert!(
        out.starts_with("pub fn resized<S: Indexed<D, T>, D: Domain, T>(\n    self: S,\n"),
        "{out}"
    );
    assert!(out.lines().all(|l| l.len() <= 100), "{out}");
}

/// An `if`-`else` that follows a closure's `=>` puts its `else` one level
/// deeper than the closure.
#[test]
fn indents_the_else_of_an_if_after_an_arrow() {
    let src = "f(\n    id,\n    (nf, of) => if let _ = nf.set: nf.clone() else: (set: of.set.clone(), add: of.add + nf.add, more: of.more),\n)\n";
    let want = "f(\n    id,\n    (nf, of) => if let _ = nf.set: nf.clone()\n        else: (set: of.set.clone(), add: of.add + nf.add, more: of.more),\n)\n";
    assert_eq!(fmt(src), want);
}

/// A declaration with one parameter breaks in its body, not around the
/// parameter.
#[test]
fn keeps_a_lone_parameter_on_the_declaration_line() {
    let src = "impl FromOp<?T> for type_of(max):\n    fn monoid(self) -> Monoid<?T> = Monoid(None, (a, b) => present(a, b, (x, y) => max(x, y)), x => x)\n";
    let out = fmt(src);
    assert!(
        out.contains("    fn monoid(self) -> Monoid<?T> = Monoid(\n"),
        "{out}"
    );
    assert_eq!(fmt(&out), out);
}

/// A broken parameter list puts the named parameters after `;` on lines of
/// their own, like those before it; a list with a `;` gains no last comma.
#[test]
fn breaks_parameters_at_the_semicolon_too() {
    let src = "pub fn keyed<S: Seq<T>, T, K>(self: S; by: T -> K) -> lends(self, by) KeyedBy<S, T, K> = KeyedBy(self, by)\n";
    let want = "pub fn keyed<S: Seq<T>, T, K>(\n    self: S;\n    by: T -> K\n) -> lends(self, by) KeyedBy<S, T, K> = KeyedBy(self, by)\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

/// An inline `if` that is its own statement breaks before `elif` and
/// `else`, each a line of the statement.
#[test]
fn breaks_a_long_statement_if_at_its_clauses() {
    let src = "fn join(a: M, b: M) -> M:\n    if a.val < b.val: a.clone() elif b.val < a.val: b.clone() else: MinCount(a.val.clone(), a.count + b.count)\n";
    let want = "fn join(a: M, b: M) -> M:\n    if a.val < b.val: a.clone()\n    elif b.val < a.val: b.clone()\n    else: MinCount(a.val.clone(), a.count + b.count)\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

/// The bounds of a `where` clause are not operands to break a long
/// declaration at.
#[test]
fn keeps_where_bounds_whole() {
    let src = "impl Affine<T>:\n    pub fn id() -> Affine<T> where T: Add + One + Zero = Affine(Monoid<T>.of(*).id, Monoid<T>.of(+).id)\n";
    let out = fmt(src);
    assert!(
        out.contains("where T: Add + One + Zero = Affine(\n"),
        "{out}"
    );
    assert_eq!(fmt(&out), out);
}

/// A long assignment breaks in its value, not in the index it assigns.
#[test]
fn breaks_the_value_of_an_assignment_not_its_target() {
    let src = "fn f():\n    for i in 0..=n - len:\n        for j in 0..n:\n            slow[i, j] = pre.cut(j) - pre.cut(i) + (i + 1..j).map(k => slow[i, k] + slow[k, j]).min()!\n";
    let out = fmt(src);
    assert!(
        out.contains("            slow[i, j] = pre.cut(j) -\n"),
        "{out}"
    );
    assert_eq!(fmt(&out), out);
}

/// An `assert` with a message is not broken at its condition's operators.
#[test]
fn keeps_an_assert_message_with_its_condition() {
    let src = "fn f():\n    if let b = other.first: assert aaaaaaaaaaaa < b, \"`join` needs every key of `self` below every key of `other`\"\n";
    assert_eq!(fmt(src), src);
}

/// A list of many short elements fills lines instead of taking one each.
#[test]
fn fills_a_long_list_of_short_elements() {
    let src = "for k in [-2 * n, -n - 1, -n, -n + 1, -129, -128, -65, -64, -63, -1, 0, 1, 63, 64, 65, 127, 128, 129, n - 1, n + 1, 2 * n]:\n    f(k)\n";
    let want = "for k in [\n    -2 * n, -n - 1, -n, -n + 1, -129, -128, -65, -64, -63, -1, 0, 1, 63, 64, 65, 127, 128, 129,\n    n - 1, n + 1, 2 * n,\n]:\n    f(k)\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}
