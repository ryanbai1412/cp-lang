// expect: ok, output "26 7 10"
// rule: trace.4
// tool: run
// has: "s = SegTree(n=3, all=26, values=[11, 12, 3])"
// has: "d = SegTree(n=3, values=[1, 7, 8])"
// has: "sparse = SegTree(n=999999900, start=100, all=10)"
// has: "xs, table, pair = [Some(true), None], {3: false}, (1, true)"
// has: "rows = [[1, 2], [3, 4]]"
var s = SegTree(+, [1, 2, 3], act: add)
s.apply(0..2, 10)
var d = SegTree(a: [1, 2, 3], act: add)
d.apply(1..3, 5)
var sparse = SegTree<Int, Int>(+, over: 100..1_000_000_000, act: add)
sparse.apply(105..110, 2)
debug(s)
debug(d)
debug(sparse)
let xs: List<?Bool> = [Some(true), None]
var table = HashMap<Int, Bool>()
table[3] = false
let pair = (1, true)
debug(xs, table, pair)
let rows = [[1, 2], [3, 4]]
debug(rows)
print(s.all, d.get(1), sparse.all)
