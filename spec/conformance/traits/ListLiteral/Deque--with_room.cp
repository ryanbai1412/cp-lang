// expect: ok, output "0"
// engines: next
use std.deque.{Deque}
use std.literal.{ListLiteral}
fn mk<A: ListLiteral<Int>>() -> A = A.with_room(3)
let d: Deque<Int> = mk()
print(d.len)
