// expect: ok, output "2/1"
// engines: next
use std.math.{Ratio}
print(Ratio(1, 2) / Ratio(1, 4))
