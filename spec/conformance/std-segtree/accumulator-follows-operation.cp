// expect: ok, output "18 27 9"
// rule: std.segtree.SegTree.all 08.1.9
// A sum can outgrow one cell. Maxima retain the bounded type.
domain V = 0..3
let a: [V]1..=9 = [9, 8, 1]
var t = SegTree(+, a)
let before: Int = t.all
t.set(V(2), 10)
print(before, t.all, SegTree(max, a).all)
