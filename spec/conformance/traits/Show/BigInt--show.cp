// expect: ok, output "-123"
// engines: next
use std.math.{BigInt}
print(BigInt.from_str("-000123"))
