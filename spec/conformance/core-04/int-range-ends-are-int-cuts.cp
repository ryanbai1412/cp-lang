// expect: ok, output "92 14\n5 3"
// rule: 04.4.30
// An integer range's cut before `x` is the `Int` `x`, so run-time `Int` ends up to its end
// read a list scan's folds and a range type's slice without trapping.
let xs = [3, 1, 4, 1, 5]
let n = xs.len
let q = [xs[i] for i in 0..n].scan(+)
var t = 0
for l in 0..=n:
    for r in l..=n: t += q.fold(l..r)
print(t, q.cut(n))
let p = [1, 2, 3].scan(+)
var u: [0..4]Int = 1
let (l, r) = (1, 4)
print(p.fold(l..3), u[l..r].sum())
