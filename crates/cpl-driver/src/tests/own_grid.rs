//! The ownership grid: each rule × value kind × context as a snippet with its verdict, checked
//! in process (plan/next/research/ownership-v2/p17-plan.md, p1.7.7). A plain kind copies, so
//! every rule accepts it; a heap kind, or an opaque generic `T`, gets the rule's code.

use super::*;

/// A value kind: its type, two values of it, and whether it copies. A generic kind's values
/// come from its fn's params, so its contexts are fn bodies.
struct Kind {
    name: &'static str,
    ty: &'static str,
    vals: (&'static str, &'static str),
    plain: bool,
    bound: Option<&'static str>,
}

const KINDS: &[Kind] = &[
    Kind {
        name: "Int",
        ty: "Int",
        vals: ("1", "2"),
        plain: true,
        bound: None,
    },
    Kind {
        name: "Str",
        ty: "Str",
        vals: ("\"x\"", "\"y\""),
        plain: false,
        bound: None,
    },
    Kind {
        name: "List",
        ty: "List<Int>",
        vals: ("[1]", "[2]"),
        plain: false,
        bound: None,
    },
    Kind {
        name: "T",
        ty: "T",
        vals: ("1", "2"),
        plain: false,
        bound: Some("T: Clone"),
    },
    Kind {
        name: "T:Copy",
        ty: "T",
        vals: ("1", "2"),
        plain: true,
        bound: Some("T: Copy"),
    },
];

/// A rule: a body over the two values `a` and `b`, and the code a heap kind gets.
struct Rule {
    name: &'static str,
    body: &'static str,
    heap: Option<&'static str>,
}

const RULES: &[Rule] = &[
    Rule {
        name: "use after move",
        body: "let c = a\nlet d = a",
        heap: Some("E0608"),
    },
    Rule {
        name: "move into a list",
        body: "let xs = [a]\nlet d = a",
        heap: Some("E0608"),
    },
    Rule {
        name: "write while an item is lent",
        body: "var xs = [a]\nlet r = xs[0]\nxs.push(b)\nlet s = r",
        heap: Some("E0602"),
    },
    Rule {
        name: "clone then use",
        body: "let c = a.clone()\nlet d = a",
        heap: None,
    },
    Rule {
        name: "reassign after move",
        body: "let c = a\na = b\nlet d = a",
        heap: None,
    },
    Rule {
        name: "move in a loop",
        body: "for i in 0..2:\n    let c = a",
        heap: Some("E0608"),
    },
];

const CONTEXTS: &[&str] = &["top", "fn", "loop"];

fn indent(s: &str, by: &str) -> String {
    s.lines().map(|l| format!("{by}{l}\n")).collect()
}

/// The program for `rule` over `kind` in context `cx`. `a` and `b` are made fresh where the
/// body runs, so a loop's body moves nothing made outside it.
fn program(rule: &Rule, kind: &Kind, cx: &str) -> String {
    let (x, y) = kind.vals;
    let decls = match kind.bound {
        Some(_) if kind.plain => "var a = p\nvar b = q\n".to_string(),
        Some(_) => "var a = p.clone()\nvar b = q.clone()\n".to_string(),
        None => format!("var a: {t} = {x}\nvar b: {t} = {y}\n", t = kind.ty),
    };
    let body = decls + rule.body + "\n";
    let body = match cx {
        "loop" => format!("for k in 0..1:\n{}", indent(&body, "    ")),
        _ => body,
    };
    match (kind.bound, cx) {
        (Some(b), _) => format!(
            "fn go<{b}>(p: T, q: T):\n{}go({x}, {y})\n",
            indent(&body, "    ")
        ),
        (None, "top") => body,
        (None, _) => format!("fn go():\n{}go()\n", indent(&body, "    ")),
    }
}

/// What the compiler says: `ok`, or the codes of its errors.
fn verdict(src: &str) -> String {
    match compile(src, &Roots::std(), false, None, Checks::CHECKED) {
        Ok(_) => "ok".into(),
        Err(ds) => {
            let mut codes: Vec<String> = (ds.iter())
                .filter_map(|d| {
                    let s = d.to_string();
                    let i = s.find(": E")?;
                    Some(s[i + 2..i + 7].to_string())
                })
                .collect();
            codes.dedup();
            codes.join(",")
        }
    }
}

#[test]
fn a_relayed_field_is_read_only_until_rebound_to_an_owner() {
    let program = "struct Boxed:
    xs: List<Int>
fn grow(x: Boxed):
    let first = x.xs
    var row = first
    row.push(4)
grow(Boxed([1]))
";
    assert_eq!(verdict(program), "E0403");
    let owned = program.replace("row.push", "row = [3]\n    row.push");
    assert_eq!(verdict(&owned), "ok");
}

#[test]
fn an_index_assignment_reads_its_rhs_before_lending_the_destination() {
    let program = "fn set_at<T>(mut xs: List<T>, i: Int, j: Int):
    xs[i] = xs[j]
var xs = [[1], [2]]
set_at(mut xs, 0, 1)
print(xs)
";
    assert_eq!(verdict(program), "ok");
}

#[test]
fn sibling_heap_cells_proven_apart_can_be_lent_together() {
    let program = "fn exchange(mut rows: List<List<Int>>, i: Int, j: Int):
    if i != j: swap(mut rows[i], mut rows[j])
var rows = [[1], [2]]
exchange(mut rows, 0, 1)
";
    assert_eq!(verdict(program), "ok");
}

#[test]
fn an_optional_payload_stays_lent_across_later_tests() {
    let program = "fn reset(mut xs: List<?List<Int>>) -> ?Int:
    xs.clear()
    Some(1)
fn f():
    var xs = [Some([1, 2])]
    let y = xs[0]?.len + reset(mut xs)?
    print(y ?? 0)
f()
";
    assert_eq!(verdict(program), "E0602");
    assert_eq!(verdict(&program.replace("xs[0]?", "xs[0].clone()?")), "ok");
}

#[test]
fn named_arguments_move_in_parameter_order_after_the_receiver() {
    let program =
        "fn combine(self: List<Int>; seen: List<Int>, var taken: List<Int>, extra: Int = 0) -> Int:
    self.len + seen.len + taken.len + extra
fn go() -> Int:
    var a = [1]
    var b = [2]
    var c = [3]
    let n = a.combine(taken: c, seen: b)
    n + a.len + b.len
print(go())
";
    assert_eq!(verdict(program), "ok");
    assert_eq!(
        verdict(&program.replace("n + a.len + b.len", "n + c.len")),
        "E0608"
    );
}

#[test]
fn only_a_lent_yield_can_share_an_opaque_value_between_fields() {
    let program = "fn pairs<T>(xs: List<T>, f: T -> T) -> yields lends(xs) (T, T):
    for x in xs:
        let value = f(x)
        yield (value, value)
for pair in pairs([1, 2], x => x + 1): print(pair._0)
";
    assert_eq!(verdict(program), "ok");
    assert_eq!(verdict(&program.replace("lends(xs) ", "")), "E0608");
}

/// A cell the checker gets wrong today, with the p1.7 step that fixes it.
fn known(r: &Rule, k: &Kind) -> Option<&'static str> {
    match (k.name, r.heap) {
        ("T", Some(_))
            if !matches!(
                r.name,
                "use after move"
                    | "move in a loop"
                    | "move into a list"
                    | "write while an item is lent"
            ) =>
        {
            Some("p1.7.2: `own::check` checks a generic body where it is defined")
        }
        ("T:Copy", _) if r.name == "clone then use" => Some("p1.7.4: `T: Copy` gives `Clone`"),
        _ => None,
    }
}

#[test]
fn the_ownership_grid_holds() {
    let mut cells = Vec::new();
    for r in RULES {
        for k in KINDS {
            let cxs = if k.bound.is_some() {
                &CONTEXTS[1..]
            } else {
                CONTEXTS
            };
            for cx in cxs {
                let want = if k.plain {
                    "ok"
                } else {
                    r.heap.unwrap_or("ok")
                };
                cells.push((r, k, *cx, want, program(r, k, cx)));
            }
        }
    }
    let got: Vec<String> = std::thread::scope(|s| {
        let hs: Vec<_> = (cells.chunks(cells.len().div_ceil(6)))
            .map(|ch| s.spawn(move || ch.iter().map(|c| verdict(&c.4)).collect::<Vec<_>>()))
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let mut wrong = Vec::new();
    for ((r, k, cx, want, src), got) in cells.iter().zip(&got) {
        let cell = format!("{} × {} × {cx}", r.name, k.name);
        match (got == want, known(r, k)) {
            (false, None) => wrong.push(format!("{cell}: want {want}, got {got}\n{src}")),
            (true, Some(step)) => wrong.push(format!(
                "{cell} is right now; drop it from `known` ({step})"
            )),
            _ => {}
        }
    }
    assert!(
        wrong.is_empty(),
        "{} cells:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
