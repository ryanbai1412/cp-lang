// expect: ok, output "9 3"
// engines: next
use std.deque.{Deque}
var d = Deque.of([3, 1, 4])
d[1] = 9
print(d[1], d.len)
