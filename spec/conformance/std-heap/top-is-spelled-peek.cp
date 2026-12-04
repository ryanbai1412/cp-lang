// expect: E0203
// has: "`top` is spelled `peek`: `h.peek`"
// C++'s and Python's `top()` on a heap names `peek`, a getter, so the fix reads it without `()`.
use std.heap.{Heap}
var h: Heap<Int> = Heap()
h.push(1)
print(h.top())  // <- here
