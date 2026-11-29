// expect: ok, output "3 2"
// engines: next
use std.deque.{Deque}
let d = Deque.of([3, 1, 4])
print(d.keys.len, d.keys.nth(2))
