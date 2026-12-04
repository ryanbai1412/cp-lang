// expect: ok, output "1"
// engines: next
use std.algebra.{Comm, Monoid}
let c = Comm(Monoid<Int>.of(*))
print(c.id)
