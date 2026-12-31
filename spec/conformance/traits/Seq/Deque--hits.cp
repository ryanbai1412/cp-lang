// expect: ok, output "7 0\n5 1\n9 2"
// engines: next
use std.deque.Deque
var q: Deque<Int> = [5, 9]
q.push_front(7)
for (x, h) in q.hits(): print(x, h.key)
