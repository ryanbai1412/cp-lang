// expect: ok, output "3/1"
// engines: next
use std.math.Ratio
print(Ratio.from_int(-2) + Ratio.from_int(5))
