// expect: ok, output "1 7 8"
// rule: std.segtree.SegTree.new
// With `act:` and no `op` the tree applies range tags and reads one point at a time.
domain P = 0..3
var d = SegTree(a: [P] i => Int(i) + 1, act: add)
d.apply(P(1)..=P(2), 5)
print(d.get(P(0)), d.get(P(1)), d.get(P(2)))
