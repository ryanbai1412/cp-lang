// expect: ok, output "5 20\n6"
// rule: std.segtree.SegTree.new
// A range type as the positions has its own count, not `Int`'s: `fill:` fills all four.
let s = SegTree<0..4, Int>(+, fill: 5)
print(SegTree<0..4, Int>(max, fill: 5).fold(1..3), s.all)
print(SegTree<0..4, Int>(+, [0..4] i => i).all)
