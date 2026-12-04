// expect: ok, output "1/2"
// engines: next
use std.math.{Ratio}
print(Ratio(2, 3) * Ratio(3, 4))
