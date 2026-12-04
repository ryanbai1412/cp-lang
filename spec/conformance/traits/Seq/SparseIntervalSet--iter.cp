// expect: ok, output "0 3\n10 2"
// engines: next
use std.interval.{SparseIntervalSet}
var s = SparseIntervalSet()
s.add(10..12)
s.add(0..3)
for r in s: print(r.first!, r.len)
