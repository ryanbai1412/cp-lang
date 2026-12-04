// expect: ok, output "5"
// engines: next
use std.algebra.{Monoid}
let m = Monoid<Int>.of(+)
print(m.lift(5))
