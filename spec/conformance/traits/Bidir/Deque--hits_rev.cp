// expect: ok, output "9 2\n5 1\n7 0"
// engines: next
use std.deque.Deque
var q: Deque<Int> = [5, 9]
q.push_front(7)
for (x, h) in q.hits_rev(): print(x, h.key)
