// expect: ok, output "5"
// engines: next
use std.algebra.{RangeFold}
domain P = 0..4
fn total<R: RangeFold<P, Int>>(t: R) -> Int = t.fold(P(1)..P(3))
let s = SegTree<P, Int>(+, [P] i => Int(i) + 1)
print(total(s))
