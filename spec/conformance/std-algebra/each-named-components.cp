// expect: ok, output "12 5"
// `each(sum: +, hi: max)` is one op on records with those fields (lib/ops-ranges.md §2, decision 323).
domain V = 0..4
let a: [V]Int = [3, 5, 1, 3]
var nm = SegTree(each(sum: +, hi: max), [V] i => (sum: a[i], hi: a[i]))
let f = nm.fold(V.first!..=V.last!)
print(f.sum, f.hi)
