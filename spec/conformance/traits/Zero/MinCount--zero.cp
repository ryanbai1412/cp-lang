// expect: ok, output "0 YES 1"
// engines: next
use std.algebra.{MinCount}
fn z<T: Zero>() -> T = T.zero
let m: MinCount<Int> = z()
print(m.count, yes(m.val == Int.MAX), (m + MinCount.of(4)).count)
