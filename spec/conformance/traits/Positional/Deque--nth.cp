// expect: ok, output "4"
// engines: next
use std.deque.{Deque}
let d = Deque.of([3, 1, 4])
print(d.nth(2))
