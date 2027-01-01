// expect: ok, output "1 0 1 8"
// rule: 08.1.9 std.segtree.SegTree.all
// A named closure has no identity even when it computes the same result as a bare operator.
domain D = 0..2
let both = (x: Bool, y: Bool) => x and y
let a: [D]Bool = [true, false]
let empty = D(0)..D(0)
let x: Bool = SegTree(and, a).fold(empty)
let y: Bool = SegTree(or, a).fold(empty)
let z: ?Bool = SegTree(both, a).fold(empty)
let w: [D]1..=9 = [4, 8]
print(Int(x), Int(y), Int(z == None), SegTree(max, w).all)
