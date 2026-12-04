// expect: ok, output "-3"
// engines: next
use std.math.{BigInt}
print(BigInt.from_int(-7) / BigInt.from_int(3))
