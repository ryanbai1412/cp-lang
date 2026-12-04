// expect: ok, output "1/6"
// engines: next
use std.math.{Ratio}
print(Ratio(1, 2) - Ratio(1, 3))
