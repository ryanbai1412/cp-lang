// expect: ok, output "YES NO"
// engines: next
use std.dsu.{ParityDsu}
domain V = 0..3
var d = ParityDsu<V>()
d.unite(V(0), V(1))
let m = d.mark()
d.unite(V(1), V(2))
d.undo_to(m)
print(yes(d.same(V(0), V(1))), yes(d.same(V(1), V(2))))
