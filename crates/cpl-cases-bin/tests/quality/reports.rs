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

pub(super) fn examples() -> Vec<Case> {
    [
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
        "syntax/inline-if" | "syntax/xor" | "field-called/dist" | "field-called/adjacent"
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
