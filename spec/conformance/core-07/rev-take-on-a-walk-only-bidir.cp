// expect: ok, output "[4, 3]\n[6, 4]\n[1, 2]"
// rule: 07.4.7
// A `Bidir` that isn't `Indexed` reverses to `RevWalk<S>`, which walks backwards without buffering; its `take` is the lazy `Clipped`, and reversing it again gives the source back.
use std.deque.{Deque}
let d = Deque.of([1, 2, 3, 4])
print(d.rev.take(2).collect())
let a = [1, 2, 3, 4, 5, 6]
print(a.filter(x => x % 2 == 0).rev.take(2).collect())
print(d.rev.rev.take(2).collect())
