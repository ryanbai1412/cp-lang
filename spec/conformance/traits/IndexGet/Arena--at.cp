// expect: ok, output "5 6"
// engines: next
use std.marks.{Arena}
var a = Arena<Int>()
let i = a.alloc(5)
let j = a.alloc(6)
print(a[i], a[j])
