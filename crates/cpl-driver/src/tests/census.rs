//! `Built::census`: the generated-code counts `cpl-dev code` prints.

use super::*;

#[test]
fn a_lender_keeps_the_indexed_receiver_in_place() {
    let src = "struct Rows:
    var xs: List<List<Int>>
    fn last(self) -> lends List<Int> = xs[0]
    fn last(mut self) -> lends mut List<Int> = xs[1]
fn run(mut rows: List<Rows>):
    rows[0].last().push(3)
var rows = [Rows([[1], [2]])]
run(mut rows)
";
    let opened = Opened::new(src);
    for owned in [true, false] {
        let made = opened.built().made(owned).unwrap();
        assert!(!made.iter().any(|(name, _)| name == "run"), "{made:?}");
    }
}

#[test]
fn an_indexed_store_transfers_its_value_before_the_key() {
    let src = "fn run():
    var b = [7]
    var xs = [[1]]
    fn key() -> Int:
        0
    xs[key()] = b
    print(xs[0].len)
run()
";
    let opened = Opened::new(src);
    // Before inlining, the region that lends the cell can still copy
    // into the destination. The earlier binding must already transfer.
    let made = opened.built().made(true).unwrap();
    assert!(
        !made
            .iter()
            .any(|(name, copy)| name == "run" && copy.temp == "$rhs"),
        "{made:?}"
    );
    let made = opened.built().made(false).unwrap();
    assert!(!made.iter().any(|(name, _)| name == "run"), "{made:?}");
}

#[test]
fn widening_a_constructor_keeps_its_fresh_lists() {
    let src = "domain I = 0..5
var tree = SegTree<I, Int, Int>(max, fill: 0, act: add)
tree.apply(.., 3)
print(tree.fold(..))
";
    let opened = Opened::new(src);
    for owned in [true, false] {
        let made = opened.built().made(owned).unwrap();
        assert!(made.is_empty(), "{made:?}");
    }
}

#[test]
fn reading_a_fixed_optional_uses_its_payload_in_place() {
    let src = "fn length(x: ?List<Int>) -> Int:
    let n = x?.len
    n ?? 0
print(length(Some([1, 2])))
";
    let made = Opened::new(src).built().made(true).unwrap();
    assert!(!made.iter().any(|(name, _)| name == "length"), "{made:?}");
}

#[test]
fn an_indexed_optional_binds_the_lent_result_once() {
    let src = "fn length(xs: List<?List<Int>>, i: Int) -> Int:
    let n = xs[i]?.len
    n ?? 0
print(length([Some([1, 2])], 0))
";
    let made = Opened::new(src).built().made(true).unwrap();
    assert!(!made.iter().any(|(name, _)| name == "length"), "{made:?}");
}

#[test]
fn formatting_an_enum_reads_its_tag_without_copying_the_receiver() {
    use cpl_ir::census::Root;

    let src = "enum Ev = Add(xs: List<Int>) | End
fn describe(x: Ev):
    print(x)
describe(Ev.Add([1, 2]))
";
    let made = Opened::new(src).built().made(true).unwrap();
    assert!(
        !made
            .iter()
            .any(|(name, copy)| { name == "write_fmt" && copy.root == Root::Lent && copy.whole }),
        "{made:?}"
    );
}

#[test]
fn a_conditional_binding_keeps_the_line_of_a_fallible_arm() {
    let choose = |yes: &str| {
        let src = format!(
            "fn choose(x: Int) -> Int = if x > 0: {yes} else: 7\nprint(choose(read<Int>()))\n"
        );
        let cpp = compile(&src, &Roots::std(), false, None, Checks::NONE)
            .expect("compiles")
            .cpp_readable()
            .unwrap();
        cpp.split_once("// choose\n")
            .unwrap()
            .1
            .split("//")
            .next()
            .unwrap()
            .to_string()
    };
    assert!(choose("x").contains('?'));
    let division = choose("9 / x");
    assert!(division.contains("cpl_at = 1;"));
    assert!(!division.contains('?'));
}

#[test]
fn standard_input_alone_needs_no_string_tokenizer() {
    let tokenizer = |src: &str| {
        compile(src, &Roots::std(), false, None, Checks::NONE)
            .expect("compiles")
            .cpp_parts()
            .unwrap()
            .iter()
            .any(|(name, _)| name == "fn skip_blank")
    };
    assert!(!tokenizer("print(read<Int>())\n"));
    assert!(tokenizer(
        "print(read<Int>())\nprint(read<Int>(from: \"42\")!)\n"
    ));
}

#[test]
fn modular_products_keep_the_generator_search_only_when_needed() {
    let searches = |modulus: &str| {
        let src =
            format!("type Z = Mod<{modulus}>\nlet a = read<List<Z>>()\nprint(convolve(a, a))\n");
        compile(&src, &Roots::std(), false, None, Checks::NONE)
            .expect("compiles")
            .cpp_parts()
            .unwrap()
            .iter()
            .any(|(name, _)| name == "fn primitive_root")
    };
    assert!(!searches("998_244_353"));
    assert!(!searches("1_000_000_007"));
    assert!(searches("257"));
}

#[test]
fn compact_cpp_only_declares_globals_still_used_after_localization() {
    let globals = |src: &str| {
        let program = compile(src, &Roots::std(), false, None, Checks::NONE).expect("compiles");
        program
            .cpp_parts()
            .unwrap()
            .into_iter()
            .find(|(name, _)| name == "globals")
            .unwrap()
            .1
    };
    assert!(globals("let n = read<Int>()\nprint(n + 1)\n").is_empty());
    assert!(globals("let n: ?Int = Some(read<Int>())\nprint(n ?? 0)\n").is_empty());
    assert!(globals("var xs = [read<Int>()]\nxs.push(2)\nprint(xs[0])\n").is_empty());
    // Each test reads the one line end; `xs` is still a local.
    let each = globals("@!multitest\nlet xs = [read<Int>()]\nprint(xs[0])\n");
    assert_eq!(each.matches("{}").count(), 1, "{each}");
    assert!(!globals("var xs = [1]\n@!multitest\nxs.push(2)\nprint(xs.len)\n").is_empty());
    assert!(
        !globals("let xs = [read<Int>()]\nfn head() -> Int = xs[0]\nprint(head())\n").is_empty()
    );
    let shared = "var n = 0\nfn inc():\n    n += 1\ninc()\nprint(n)\n";
    assert!(!globals(shared).is_empty());
}

#[test]
fn compact_cpp_only_declares_the_back_edge_of_mutual_recursion() {
    let prototypes = |src: &str| {
        let program = compile(src, &Roots::std(), false, None, Checks::NONE).expect("compiles");
        let parts = program.cpp_parts().unwrap();
        let (_, text) = parts.iter().find(|(name, _)| name == "prototypes").unwrap();
        text.matches(';').count()
    };
    let direct = "fn f(n: Int) -> Int = if n == 0: 0 else: f(n - 1)\nprint(f(2))\n";
    let mutual = "fn f(n: Int) -> Int = if n == 0: 0 else: g(n - 1)\n\
                  fn g(n: Int) -> Int = if n == 0: 1 else: f(n - 1)\nprint(f(2))\n";
    assert_eq!(prototypes(direct), 0);
    assert_eq!(prototypes(mutual), 1);
}

/// A written `.clone()` is a copy the source asked for: the census counts it as a clone and
/// `made` leaves it out: in every fn, before and after `opt`, the copies that are not clones
/// are exactly the ones `made` lists (decision 767).
#[test]
fn a_written_clone_is_not_a_copy_the_compiler_made() {
    let head = "let n = read<Int>()\nvar a = [n, 2]\n";
    let src = format!("{head}let b = a.clone()\na.push(3)\nprint(b.len, a.len, \"x\")\n");
    let built = Opened::new(&src).built();
    for owned in [true, false] {
        let rows = built.census(owned).unwrap_or_else(|ds| panic!("{ds:?}"));
        let made = built.made(owned).unwrap_or_else(|ds| panic!("{ds:?}"));
        let main = rows.iter().find(|(l, _)| l == "main").map(|(_, c)| *c);
        assert_eq!(main.map(|c| c.clones), Some(1), "{rows:?}");
        let mut labels: Vec<&String> = rows.iter().map(|(l, _)| l).collect();
        labels.dedup();
        for l in labels {
            let unasked: u32 = (rows.iter().filter(|(m, _)| m == l))
                .map(|(_, c)| c.copies - c.clones)
                .sum();
            let listed = made.iter().filter(|(m, _)| m == l).count();
            assert_eq!(unasked as usize, listed, "{l} owned={owned}");
        }
    }
}

/// The reversed comparison holds its left operand before reading the right one.
#[test]
fn an_indexed_comparison_keeps_the_left_operand_lent() {
    let src = "fn best(names: List<Str>) -> Int:\n    var b = 0\n    for i in 1..names.len:\n        if names[i] > names[b]:\n            b = i\n    b\nprint(best([\"b\", \"c\", \"a\"]))\n";
    let made = Opened::new(src).built().made(true).unwrap();
    assert!(!made.iter().any(|(name, _)| name == "best"), "{made:?}");
}

#[test]
fn a_comparison_reads_a_field_of_a_read_parameter_in_place() {
    let src = "struct Entry:
    name: Str
fn after(x: Entry, y: Str) -> Bool:
    x.name > y
print(yes(after(Entry(\"c\"), \"a\")))
";
    let made = Opened::new(src).built().made(true).unwrap();
    assert!(!made.iter().any(|(name, _)| name == "after"), "{made:?}");
}

#[test]
fn choosing_between_lent_fields_keeps_both_arms_lent() {
    let src = "struct Boxed:
    xs: List<Int>
fn sizes(x: Boxed, y: Boxed, choose: Bool) -> Int:
    let first = x.xs
    let second = first
    let row = if choose: second else: y.xs
    row.len + first.len + second.len
let x = Boxed([1, 2, 3])
let y = Boxed([4])
print(sizes(x, y, true), sizes(x, y, false), x.xs.len)
";
    let opened = Opened::new(src);
    for owned in [true, false] {
        let made = opened.built().made(owned).unwrap();
        assert!(!made.iter().any(|(name, _)| name == "sizes"), "{made:?}");
    }
}

#[test]
fn a_loop_can_rebind_a_lent_field_without_releasing_it() {
    let src = "struct Boxed:
    xs: List<Int>
fn sum_lengths(x: Boxed, y: Boxed, choose: Bool) -> Int:
    var row = x.xs
    var n = 0
    for i in 0..3:
        n += row.len
        row = if choose: y.xs else: x.xs
    n
let x = Boxed([1, 2, 3])
let y = Boxed([4])
print(sum_lengths(x, y, true), sum_lengths(x, y, false), x.xs.len)
";
    let opened = Opened::new(src);
    for owned in [true, false] {
        let made = opened.built().made(owned).unwrap();
        assert!(
            !made.iter().any(|(name, _)| name == "sum_lengths"),
            "{made:?}"
        );
    }
}

#[test]
fn a_made_copy_names_the_compiler_temporary_it_fills() {
    let src = "struct Entry:
    name: Str
fn after(mut x: Entry, y: Str) -> Bool:
    x.name > y
var x = Entry(\"c\")
print(yes(after(mut x, \"a\")))
";
    let made = Opened::new(src).built().made(true).unwrap();
    let temps: Vec<_> = made
        .iter()
        .filter(|(name, _)| name == "after")
        .map(|(_, m)| m.temp.as_str())
        .collect();
    assert_eq!(temps, ["$lhs"], "{made:?}");
}

/// `cpl-dev code`'s counts name what each fn's optimized code costs. An explicit `.clone()`
/// adds a heap copy to the fn that calls it; the same program without it has one fewer. An
/// index is a bounds check in the fn that reads the cell, and a list's storage is made where
/// std reserves it. Arithmetic on plain values counts none of these.
#[test]
fn the_census_counts_a_copy_a_bounds_check_and_an_allocation() {
    let census = |src: &str| {
        let s = Opened::new(src);
        s.built()
            .census(false)
            .unwrap_or_else(|ds| panic!("{ds:?}"))
    };
    let of = |rows: &[(String, cpl_ir::census::Census)], fun: &str| {
        (rows.iter().find(|(l, _)| l == fun))
            .unwrap_or_else(|| panic!("no {fun}: {rows:?}"))
            .1
    };
    let head = "let n = read<Int>()\nvar a = [n, 2]\n";
    let cloned = census(&format!(
        "{head}let b = a.clone()\na.push(3)\nprint(b.len, a.len)\n"
    ));
    let alone = census(&format!("{head}a.push(3)\nprint(a.len)\n"));
    let (c, a) = (of(&cloned, "main"), of(&alone, "main"));
    assert_eq!(c.copies, a.copies + 1, "{c:?} {a:?}");
    // check signals.perf: the planted copy grows only its fn; `clone<Int>` copies `Int`s, which
    // hold no storage, and moves out the list it builds.
    let grew: Vec<&str> = (cloned.iter())
        .filter(|(l, c)| alone.iter().all(|(m, a)| m != l || a.copies < c.copies))
        .filter(|(_, c)| c.copies > 0)
        .map(|(l, _)| l.as_str())
        .collect();
    assert_eq!(grew, ["main"], "{cloned:?} {alone:?}");
    assert_eq!(of(&alone, "reserve<Int>").allocs, 1);
    let index = census(&format!("{head}print(a[n])\n"));
    assert_eq!(of(&index, "get<Int>").bounds, 1);
    let plain = of(&census("let n = read<Int>()\nprint(n + 1)\n"), "main");
    assert_eq!(
        (plain.copies, plain.bounds, plain.allocs),
        (0, 0, 0),
        "{plain:?}"
    );
}

/// A read parameter lends from the start. For a mutable parameter the
/// optimizer can still remove a copy if no overlapping field is written.
#[test]
fn a_copy_of_a_lent_part_never_written_becomes_a_read_in_place() {
    let read = "fn n(o: ?Str) -> Int:\n    if let Some(s) = o: return s.len\n    0\n\
                print(n(Some(\"ab\")), n(None))\n";
    let fields = |w: &str| {
        format!(
            "struct P:\n    var s: ?Str\n    var n: Int\nfn n(mut p: P) -> Int:\n\
             \x20   if let Some(s) = p.s:\n        let k = s.len\n        {w}\n        return k + p.n\n    0\n\
             var p = P(Some(\"ab\"), 0)\nprint(n(mut p), p.n)\n"
        )
    };
    let cases = [
        (read.to_string(), (0, 0)),
        (fields("p.n += 1"), (1, 0)),
        (fields("p.s = None"), (1, 1)),
    ];
    for (src, expected) in cases {
        let s = Opened::new(&src);
        let n = |owned| {
            let rows = s
                .built()
                .census(owned)
                .unwrap_or_else(|ds| panic!("{ds:?}"));
            rows.into_iter().find(|(l, _)| l == "n").expect("n").1
        };
        assert_eq!((n(true).copies, n(false).copies), expected, "{src}");
    }
}

/// A list literal's builder slot, named by no fn but the entry and copied into its binding at
/// its last read, moves there after the optimizer's `last` (design p1.7.6 rule 2).
#[test]
fn a_copy_at_the_last_read_of_a_slot_only_the_entry_names_becomes_a_move() {
    let src = "var a = [1, 2]\na.push(3)\nprint(a.len)\n";
    let s = Opened::new(src);
    let main = |owned| {
        let rows = s
            .built()
            .census(owned)
            .unwrap_or_else(|ds| panic!("{ds:?}"));
        rows.into_iter().find(|(l, _)| l == "main").expect("main").1
    };
    assert_eq!((main(true).copies, main(false).copies), (1, 0));
}

/// The same slot can be the source of both an owned argument and a view.
/// They must stay independent even when the call is the slot's last use.
#[test]
fn only_an_exclusive_last_argument_transfers_its_buffer() {
    let head = "fn take(b: List<Int>, var a: List<Int>) -> Int:
    a.push(1)
    a.len + b.len

let xs = [1, 2]
let ys = [3]
";
    for (tail, copies) in [
        ("print(take(xs, ys))", 0),
        ("print(take(xs, xs))", 1),
        (
            "for i in 1..5:\n    let row = [i]\n    print(take(xs, row))",
            0,
        ),
    ] {
        let s = Opened::new(&format!("{head}{tail}\n"));
        let rows = s
            .built()
            .census(false)
            .unwrap_or_else(|ds| panic!("{ds:?}"));
        let (_, main) = rows.iter().find(|(l, _)| l == "main").unwrap();
        assert_eq!(main.copies, copies, "{tail}");
    }
}

/// `g[p][j]` reads the row `g[p]` lends where it is (R05.3.6): the row is bound lent, so the
/// optimized code neither copies nor releases it, and `get` hands back the cell itself.
#[test]
fn a_cell_of_a_list_of_lists_reads_its_row_in_place() {
    let src = "fn walk(g: List<List<Bool>>, n: Int) -> Int:\n    var c = 0\n    for p in 0..n:\n\
               \x20       for j in 0..n:\n            if g[p][j]: c += 1\n    c\n\
               let g = [[(i + j) % 3 == 0 for j in 0..4] for i in 0..4]\nprint(walk(g, 4))\n";
    let s = Opened::new(src);
    let Ok(opt) = s.built().dump(crate::IrStage::Optimized) else {
        panic!("builds")
    };
    let body = |item: &str| {
        (opt.iter().find(|f| f.item == item))
            .unwrap_or_else(|| panic!("no {item}"))
            .text
            .clone()
    };
    let walk = body("walk");
    assert!(!walk.contains("drop"), "{walk}");
    assert!(
        walk.contains(": lent List<Bool> = at<List<Bool>>(view g, p)"),
        "{walk}"
    );
    let get = body("get<List<Bool>>");
    assert!(
        get.contains("-> lent List<Bool>") && !get.contains("drop"),
        "{get}"
    );
}

/// Saving the generic receiver across the index call in a[ks.nth(mask | bit)]
/// would copy the whole row per cell, a quadratic scan per bit.
#[test]
fn a_computed_index_in_an_update_reads_the_row_in_place() {
    let src = "fn update<S: IndexedMut<K, Int>, K: Domain>(mut row: S):\n    let ks = row.keys\n\
               \x20   for i in 0..row.len: row[ks.nth(i)] += row[ks.nth(i | 1)]\n\
               domain K = 0..4\nvar row = [K.subsets]0\nupdate(mut row)\nprint(row.len)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::NONE).expect("builds");
    let cpp = c.cpp_readable().unwrap();
    let (_, rest) = cpp.split_once("// update\n").expect("update");
    let (update, _) = rest.split_once("\n}").expect("end of update");
    assert!(!update.contains("cpl_clone"), "{update}");
}

/// A `for` counter stays below its loop's end, so its step adds with no overflow check: a loop
/// over a domain whose body does no checked arithmetic emits no checked add, and arithmetic in
/// the body still emits one (R09.3.4).
#[test]
fn a_loop_counter_steps_with_no_overflow_check() {
    let walk = |body: &str| {
        let src = format!(
            "fn walk(n: Int) -> Int:\n    domain P = 0..n\n    var s = 0\n    for p in P:\n\
             \x20       {body}\n    s\nprint(walk(read<Int>()))\n"
        );
        let c = compile(&src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
        let cpp = c.cpp_readable().unwrap();
        let at = (cpp.find("\n// walk\n")).unwrap_or_else(|| panic!("no walk:\n{cpp}"));
        let rest = &cpp[at + 1..];
        rest[..rest.find("\n}\n").expect("a body ends")].to_string()
    };
    let plain = walk("s ^= p.ord");
    assert!(!plain.contains("cpl_add("), "{plain}");
    assert!(plain.contains("cpl_add_wrap("), "{plain}");
    let skipping = walk("if s == 0: continue");
    assert!(skipping.contains("continue;"), "{skipping}");
    assert!(
        skipping
            .lines()
            .any(|line| line.contains("for(") && line.contains("cpl_add_wrap(")),
        "{skipping}"
    );
    let summed = walk("s += p.ord");
    assert!(summed.contains("cpl_add("), "{summed}");
}

#[test]
fn a_release_build_calls_no_key_check_std_makes() {
    let src = "let a = [1, 2, 3]\nprint(a[read<Int>()])\n";
    let calls = |checks| {
        let c = compile(src, &Roots::std(), false, None, checks).expect("compiles");
        let cpp = c.cpp_readable().unwrap();
        // The runtime defines it on a `static` line; any other line naming it calls it.
        (cpp.lines())
            .filter(|l| l.contains("cpl_check_key(") && !l.starts_with("static"))
            .count()
    };
    assert_eq!(calls(Checks::NONE), 0);
    assert!(calls(Checks::CHECKED) > 0);
}

#[test]
fn a_release_build_negates_with_no_overflow_check() {
    let src = "print(-read<Int>())\n";
    let calls = |checks| {
        let c = compile(src, &Roots::std(), false, None, checks).expect("compiles");
        let cpp = c.cpp_readable().unwrap();
        // The runtime defines it on a `static` line; any other line naming it calls it.
        (cpp.lines())
            .filter(|l| l.contains("cpl_neg(") && !l.starts_with("static"))
            .count()
    };
    assert_eq!(calls(Checks::NONE), 0);
    assert!(calls(Checks::CHECKED) > 0);
}

/// An operand read before an arithmetic operand stays a read of its place: the overflow check
/// each instance keeps or drops writes nothing, so `Slice.window` hands on its lent source
/// with no copy, which nothing would release.
#[test]
fn a_check_an_instance_keeps_saves_no_earlier_operand() {
    let src = "let xs = [10, 20, 30, 40, 50]\nlet sl = xs[1..4]\nprint(sl.window(0, 2).end)\n";
    let Ok(owned) = Opened::new(src).built().dump(crate::IrStage::Owned) else {
        panic!("builds")
    };
    let w = (owned.iter().find(|f| f.item.starts_with("window<")))
        .unwrap_or_else(|| panic!("no window"));
    assert!(!w.text.contains("drop"), "{}", w.text);
}

/// `s + t` reserves the joint length once and fills it by position: no walk of either string and
/// no `push` per character, whose growth and generator steps made concatenation the cost of a
/// string-building loop.
#[test]
fn a_string_concatenation_fills_one_buffer() {
    let src = "let s = \"ab\"\nlet t = \"cd\"\nprint(s + t)\n";
    let Ok(opt) = Opened::new(src).built().dump(crate::IrStage::Optimized) else {
        panic!("builds")
    };
    let f =
        (opt.iter().find(|f| f.item == "str_concat")).unwrap_or_else(|| panic!("no str_concat"));
    assert!(
        f.text.contains("reserve<Char>(") && !f.text.contains("push") && !f.text.contains("each"),
        "{}",
        f.text
    );
}
