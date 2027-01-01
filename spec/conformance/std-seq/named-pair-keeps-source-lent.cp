// expect: E0602
// rule: 06.4.2
use std.seq.*
var p = (a: [1], b: [3])
let q = p.swap
p.a[0] = 9 // <- here
print(q.b[0])
