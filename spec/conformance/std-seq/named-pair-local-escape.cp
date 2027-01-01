// expect: E0603
// rule: 06.4.2
use std.seq.*
fn bad() -> (a: List<Int>, b: List<Int>):
    let p = (a: [1], b: [3])
    p.swap // <- here
print(bad().a[0])
