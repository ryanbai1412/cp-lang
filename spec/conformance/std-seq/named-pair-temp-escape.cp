// expect: E0603
// rule: 05.2.2
use std.seq.*
let q = (a: [1], b: [2]).swap // <- here
print(q.a[0])
