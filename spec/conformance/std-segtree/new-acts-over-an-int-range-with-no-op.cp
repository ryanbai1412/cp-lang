// expect: ok, output "4 0"
// rule: std.segtree.SegTree.new
// `over:` with `act:` and no `op` tags ranges and reads points; untouched ones hold `fill`.
var d = SegTree<Int, Int>(over: 0..1_000_000_000, fill: 0, act: add)
d.apply(3..9, 4)
print(d.get(5), d.get(9))
