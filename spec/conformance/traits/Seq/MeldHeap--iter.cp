// expect: ok, output "1\n2\n3\n3"
// engines: next
use std.heap.{MeldHeap}
var h: MeldHeap<Int> = MeldHeap()
h.push(3)
h.push(1)
h.push(2)
for x in h: print(x)
print(h.len)
