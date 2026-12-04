// expect: ok, output "3 5 0"
// engines: next
// The i-th op on the i-th components; the identities' tuple is the identity.
use std.algebra.{FromOp}
fn mono<F: FromOp<(Int, Int)>>(f: F) -> Monoid<(Int, Int)> = f.monoid()
let m = mono(each(+, max))
let r = m.op((1, 5), (2, 3))
print(r.0, r.1, m.id.0)
