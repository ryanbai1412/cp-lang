// expect: ok, output "3\n1"
// engines: next
use std.interval.{IntervalSet}
var s = IntervalSet<0..10>()
s.add(6..7)
s.add(1..3)
s.add(3..4)
for r in s: print(r.len)
