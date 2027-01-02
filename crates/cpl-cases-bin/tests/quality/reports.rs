//! One edit per report. Mark the intended fragment with `|` on both sides.
//! The same reroot control separates tuple packing from missing type arguments.
use super::*;

const REROOT: &str = "@!multitest

let n: Int = read()
domain V = 1..=n

let arr: [V]Int = read()
let edges: [n - 1](u: V, v: V) = read()

let tree = Rooted(Graph.undirected(edges), V.first!)

tree.reroot(
    Monoid<(mn: Int, ans: Int)>.of(each(min, +)),
    finish: (val, u) => (mn: val.mn, ans: val.ans + Int(arr[u] < val.mn))
)
";

// D3dAr3l0Ma combines both edits below. It is not a one-cause snapshot.
pub(super) fn reroot(ws: &mut Workspace, file: &FileId, score: &mut Score) {
    use cpl_diag::codes::{INFERENCE_NEEDS_ANNOTATION, LENT_ESCAPES, MISSING_IMPL};
    let old = "Monoid<(mn: Int, ans: Int)>.of(each(min, +))";
    let case = Case::new(
        "reroot/packed-untyped".into(),
        REROOT,
        REROOT.find(old).unwrap(),
        old,
        "Monoid.of(each((mn: min, ans: +)))",
    );
    let diags = check(ws, file, &case.broken);
    build_locations(ws, file, &case, &diags, score);
    let at = case.broken.find("val.mn").unwrap();
    let inference: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        matches!(&inference[..], [d] if d.code == INFERENCE_NEEDS_ANNOTATION
        && d.span.text(&case.broken) == "val" && d.span.start as usize == at
        && d.help.as_ref().is_some_and(|h| h.contains("`val`"))),
        "{inference:?}"
    );

    // Follow the advice: only the independent argument packing error remains.
    let typed = case
        .broken
        .replace("(val, u)", "(val: (mn: Int, ans: Int), u)");
    let packing = check(ws, file, &typed);
    let errors: Vec<_> = packing
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        matches!(&errors[..], [d] if d.code == MISSING_IMPL && d.span.text(&typed).contains("each((mn: min, ans: +))")),
        "{errors:?}"
    );
    let fixed = typed.replace("each((mn: min, ans: +))", "each(min, +)");
    assert!(!check(ws, file, &fixed)
        .iter()
        .any(|d| d.severity == Severity::Error));

    // Keep a real ownership error in the same body as the failed callback.
    let both = format!(
        "{}var adj = [[1, 2], [3]]
fn size_at(f: Int -> List<Int>, v: Int) -> Int = f(v).len
print(size_at(v => adj[v], 0))
",
        case.broken
    );
    let after = check(ws, file, &both);
    assert!(after.contains(inference[0]));
    let target = "v => adj[v]";
    let at = both.find(target).unwrap();
    assert!(
        retained(&after, &(at..at + target.len()), LENT_ESCAPES.0),
        "{after:?}"
    );
    assert_eq!(
        after
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count(),
        2
    );
}

pub(super) fn examples() -> Vec<Case> {
    [
        ("syntax/range-equals", "print((1..=|5|).len)\n", "=5"),
        ("syntax/discard", "print(|1|)\n", "_"),
        (
            "syntax/lambda-arrow",
            "print([1, 2].map(|_ =>| 1).sum())\n",
            "_ >",
        ),
        (
            "wrong-tuple/field-count",
            "use std.algebra.FromOp
fn width<Ms, T>(ms: Ms, t: T) -> Int where fields(Ms): FromOp<fields(T)> = 1
print(width((+, max), |(1, 2)|))
",
            "(1, 2, 3)",
        ),
        (
            "domain/shadow",
            "domain K = 0..4
let k = K(1)
if true:
    domain K = 1..4
    let x: K = |K(1)|
",
            "k",
        ),
        (
            "wrong-literal/range-list",
            "let xs = (0..5).map(i => i).collect()\nlet flag: Bool = |xs.len > 0|\n",
            "xs",
        ),
        (
            "wrong-tuple/each",
            &REROOT.replace("each(min, +)", "each(|min, +|)")[..],
            "(mn: min, ans: +)",
        ),
        (
            "inference/reroot",
            &REROOT.replace(
                "Monoid<(mn: Int, ans: Int)>",
                "|Monoid<(mn: Int, ans: Int)>|",
            ),
            "Monoid",
        ),
        (
            "field-called/dist",
            "domain V = 0..2
domain E = 0..1
let es: [E](u: V, v: V, w: Int) = [(u: 0, v: 1, w: 4)]
let p = dijkstra(Graph.directed(es), from: [(V(0), 0)])
debug(p.|dist[1]|)
",
            "dist(1)",
        ),
        (
            "field-called/adjacent",
            "let a = [1, 3, 5]\nprint(a.|adjacent|.map((x, y) => y - x).sum())\n",
            "adjacent()",
        ),
        (
            "wrong-argument/rooted",
            "domain V = 0..3
let edges: [2](u: V, v: V) = [(u: 0, v: 1), (u: 1, v: 2)]
let tree = Rooted(|Graph.undirected(edges)|, V.first!)
",
            "edges",
        ),
        (
            "inference/later-min",
            "var |dist: ?Int| = None\ndist min= Some(1)\ndebug(dist)\n",
            "dist",
        ),
        (
            "inference/comb",
            "type Z = Mod<998244353>\nlet c = |Comb<Z>()|\n",
            "Comb()",
        ),
        (
            "optional-drop/difference",
            "let cl = 5\nlet i = 2\ndebug(|(cl - i).abs|)\n",
            "(cl - i)?.abs",
        ),
        (
            "optional-arithmetic/left",
            "let cl: ?Int = None\nlet i = 2\nlet d: Int = |(cl - i) ?? 0|\n",
            "cl - i",
        ),
        (
            "optional-arithmetic/right",
            "let cl: ?Int = None\nlet i = 2\nlet d: Int = |(i - cl) ?? 0|\n",
            "i - cl",
        ),
        (
            "wrong-index/search",
            "domain K = 0..3\nlet zs: [K]Int = [1, 7, 8]\nlet key: |?K| = zs.first_ge(4)\n",
            "?Int",
        ),
        (
            "wrong-index/position",
            "domain K = 0..3
domain I = 1..=10
let zs: [K]I = [1, 7, 8]
let x = I(4)
if let key = zs.first_ge(x): print(abs(|zs[key]| - x))
",
            "key",
        ),
        (
            "domain/subset",
            "let k = 3\ndomain K = 0..k\ndomain A = Subset<|K|>\n",
            "k",
        ),
        (
            "wrong-callback-arity/sort",
            "var rows = [3, 1, 2]\nrows.sort(|cmp:| (a, b) => a < b)\n",
            "by:",
        ),
        (
            "syntax/xor",
            "let a = true\nlet b = false\ndebug(a |!=| b)\n",
            "^",
        ),
        (
            "syntax/inline-if",
            "let a = 1\nlet b = 2\nprint(a + |(if a < b: -b else: b)|)\n",
            "if a < b: -b else: b",
        ),
    ]
    .into_iter()
    .map(|(id, marked, new)| {
        let (before, rest) = marked.split_once('|').unwrap();
        let (old, after) = rest.split_once('|').unwrap();
        assert!(!after.contains('|'), "extra target marker: {id}");
        let good = format!("{before}{old}{after}");
        Case::new(id.into(), &good, before.len(), old, new)
    })
    .collect()
}

pub(super) fn requires_repair(id: &str) -> bool {
    matches!(
        id,
        "syntax/inline-if"
            | "syntax/range-equals"
            | "syntax/xor"
            | "field-called/dist"
            | "field-called/adjacent"
    )
}

pub(super) fn subtraction(ws: &mut Workspace, file: &FileId, cases: &[Case], score: &mut Score) {
    let mut errors = |name: &str| {
        let case = cases.iter().find(|c| c.id == name).unwrap();
        check(ws, file, &case.broken)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| (d.code, d.span))
            .collect::<Vec<_>>()
    };
    let left = errors("optional-arithmetic/left");
    let right = errors("optional-arithmetic/right");
    // The two operands have the same combined width in either order.
    score.record(
        "symmetric",
        "optional/subtraction",
        left == right
            && matches!(left.as_slice(), [(code, _)] if *code == cpl_diag::codes::TYPE_MISMATCH),
        || format!("{left:?} versus {right:?}"),
    );
}
