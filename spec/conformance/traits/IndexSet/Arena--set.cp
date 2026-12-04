// expect: ok, output "7 1"
// engines: next
use std.marks.{Arena}
struct P(a: Int)
var a = Arena<P>()
let i = a.alloc(P(1))
a[i] = P(7)
print(a[i].a, a.len)
