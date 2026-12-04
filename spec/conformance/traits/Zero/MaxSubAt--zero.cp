// expect: ok, output "-1 4"
// engines: next
// The empty summary: no best subarray.
use std.algebra.{MaxSubAt}
domain D = 0..3
fn z<T: Zero>() -> T = T.zero
let m: MaxSubAt<D> = z()
print(m.try_best ?? -1, (m + MaxSubAt.of(D(1), 4)).try_best ?? -1)
