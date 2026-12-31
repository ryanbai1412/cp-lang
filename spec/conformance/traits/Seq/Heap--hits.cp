// expect: ok, output "3 3"
// engines: next
use std.heap.{Heap}
let h = Heap.of([3])
for (x, e) in h.hits(): print(x, e)
