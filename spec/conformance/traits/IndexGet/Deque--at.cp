// expect: ok, output "1"
// engines: next
use std.deque.{Deque}
let d = Deque.of([3, 1, 4])
print(d[1])
