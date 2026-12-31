// expect: ok, output "YES 0"
// rule: std.heap.MeldHeap.meld
// Merge two independently owned heaps with long spines, emptying the donor.
use std.heap.{MeldHeap}
let n = 20_000
var h: MeldHeap<Int> = MeldHeap()
for i in 0..n: h.push(if i % 2 == 0: i else: n - i)
var g = MeldHeap<Int>()
for i in 0..n: g.push(-i)
h.meld(g.take())
let hs = h.drain()
// The alternating pushes permute 0..n. Both heaps contribute a zero.
let want = List((1 - n)..=0) + List(0..n)
print(yes(hs.is_sorted() and hs == want), g.len)
