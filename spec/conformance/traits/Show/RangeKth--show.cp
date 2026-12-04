// expect: ok, output "5 1 4 2 4"
// engines: next
use std.persistent.{RangeKth}
print(RangeKth([5, 1, 4, 2, 4]))
