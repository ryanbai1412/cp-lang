// expect: ok, output "3 1 2"
// engines: next
use std.persistent.{PersistentLazySegTree}
var t = PersistentLazySegTree(Action<Int, Int>(apply: (d, x, span) => x + d * span), a: [3, 1, 2])
print(t)
