// expect: ok, output "1 30\n7 20\n4 10"
// rule: R07.3.7
// A `Deque` is `Positional` and so `Sized`: zipped with a list, it walks backwards from the
// shorter one's end.
use std.deque.{Deque}
var d = Deque<Int>()
d.push(4)
d.push(7)
d.push(1)
print(zip(d, [10, 20, 30]).rev.collect())
