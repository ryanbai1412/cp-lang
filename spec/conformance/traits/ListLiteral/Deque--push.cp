// expect: ok, output "2 5"
// engines: next
use std.deque.{Deque}
use std.literal.{ListLiteral}
fn mk<A: ListLiteral<Int>>() -> A:
    var a = A.with_room(0)
    a.push(4)
    a.push(5)
    a
let d: Deque<Int> = mk()
print(d.len, d[1])
