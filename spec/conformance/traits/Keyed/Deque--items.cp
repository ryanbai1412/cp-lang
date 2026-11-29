// expect: ok, output "0 3\n1 1\n2 4"
// engines: next
use std.deque.{Deque}
let d = Deque.of([3, 1, 4])
for (k, x) in d.items: print(k, x)
