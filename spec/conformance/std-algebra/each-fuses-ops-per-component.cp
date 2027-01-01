// expect: ok, output "3 5\n5\n3 5\n1 3"
// each(..) folds positional and named tuples component-wise, and gives a monoid.
print([(1, 5), (2, 3)].fold(each(+, max)))
print([(n: 1, hi: 5), (n: 2, hi: 3)].fold(each(n: +, hi: max)).hi)
print(each(+, max).monoid<(Int, Int)>().op((1, 5), (2, 3)))
// Named operations also work in a multiline reroot with a typed finish callback.
domain V = 0..3
let adj: [V]List<V> = [[1], [0, 2], [1]]
let t = Rooted(adj, root: 0)
let a: [V]Int = [3, 2, 1]
let result = t.reroot(
    each(mn: min, ans: +),
    lift: (x, c, p) =>
        x,
    finish: (val: (mn: Int, ans: Int), u: V) => (mn: min(val.mn, a[u]), ans: val.ans + Int(a[u] < val.mn))
)
print(result[2])
