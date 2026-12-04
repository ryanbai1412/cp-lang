// expect: ok, output "0 7"
// engines: next
use std.algebra.{Comm, Monoid}
let f = Comm(Monoid<Int>.of(+)).folds()
print(f.id, f.op(2, 5))
