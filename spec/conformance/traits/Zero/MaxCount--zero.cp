// expect: ok, output "0 YES 1"
// engines: next
// The low end of `T` with count 0.
use std.algebra.{MaxCount}
fn z<T: Zero>() -> T = T.zero
let m: MaxCount<Int> = z()
print(m.count, yes(m.val == Int.MIN), (m + MaxCount.of(4)).count)
