// expect: ok, output "7"
// engines: next
use std.algebra.{RangeFold}
domain P = 0..4
fn unit<R: RangeFold<P, Int>>(t: R) -> Int = t.monoid.op(t.monoid.id, 7)
let f = Fenwick<P, Int>()
print(unit(f))
