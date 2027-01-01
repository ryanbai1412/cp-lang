// expect: ok, output "1 3 1\n3 1 1\n3 1"
// rule: 06.4.2
use std.seq.*
fn make(mut n: Int) -> (left: Int, right: Int):
    n += 1
    (left: n, right: n + 2)
var n = 0
let r = make(mut n).swap
print(n, r.left, r.right)
let p = (a: [1], b: [3])
let q = p.swap
print(q.a[0], q.b[0], p.a[0])
fn flip<T>(p: (a: T, b: T)) -> lends(p) (a: T, b: T) = p.swap
let flipped = flip(p)
print(flipped.a[0], flipped.b[0])
