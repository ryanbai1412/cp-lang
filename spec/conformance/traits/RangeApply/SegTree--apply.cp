// expect: ok, output "26 11 3"
// engines: next
use std.algebra.{RangeApply}
domain P = 0..3
fn bump<R: RangeApply<P, Int>>(mut t: R) = t.apply(P(0)..P(2), 10)
var s = SegTree<P, Int>(+, [P] i => Int(i) + 1, act: add)
bump(mut s)
print(s.all, s.get(P(0)), s.get(P(2)))
