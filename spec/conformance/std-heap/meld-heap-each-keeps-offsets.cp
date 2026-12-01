// expect: ok, output "11 31\n11 31"
// rule: std.heap.MeldHeap.iter
// Walking a heap copies its nodes into a fresh pool; pending `add_all` offsets below the root go
// with them, so `each` reports what `drain` would.
use std.heap.{MeldHeap}
var a = MeldHeap.of([3, 22, 42])
let _ = a.pop()
a.add_all(-11)
print(a.each().collect())
print(a.drain())
