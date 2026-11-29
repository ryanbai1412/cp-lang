// expect: ok, output "3 8"
// engines: next
use std.algebra.{each}
let (n, hi) = [(1, 5), (2, 3)].fold(each(+, +))
print(n, hi)
