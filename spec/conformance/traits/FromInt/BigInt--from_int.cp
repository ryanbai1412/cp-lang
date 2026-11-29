// expect: ok, output "12345678901000"
// engines: next
use std.math.BigInt
print(BigInt.from_int(12345678901) * BigInt.from_int(1000))
