// expect: ok, output "15"
// engines: next
use std.marks.{Arena}
var a = Arena<Int>()
let i = a.alloc(5)
a[i] += 10
print(a[i])
