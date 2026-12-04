// expect: ok, output "3 1\n2 5\n0 9"
// engines: next
// Every entry in pop order.
use std.heap.{IndexedHeap}
domain V = 0..4
var h: IndexedHeap<V, Int> = IndexedHeap()
h.set(V(2), 5)
h.set(V(0), 9)
h.set(V(3), 1)
for (v, k) in h: print(v, k)
