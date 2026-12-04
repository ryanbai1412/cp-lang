// expect: ok, output "0 3 0\n3 2 1\n5 5 0"
// engines: next
use std.interval.{SparseIntervalMap}
var m = SparseIntervalMap(0, 10, 0)
m.assign(3..5, 1)
for p in m: print(p.range.first!, p.range.len, p.val)
