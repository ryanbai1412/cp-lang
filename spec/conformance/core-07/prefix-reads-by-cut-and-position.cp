// expect: ok, output "3 3"
// rule: 07.1.6
// A `Prefix` has two reads: `p[v]` folds through position `v`, `p[c]` folds left of cut `c`.
domain V = 0..3
let p = Prefix<V, Int>([V] v => 1 + Int(v))
print(p[V(1)], p[V.cuts.nth(2)])
