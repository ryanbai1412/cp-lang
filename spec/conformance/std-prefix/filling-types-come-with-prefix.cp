// expect: ok, output "7"
use std.prefix.{FillPrefix, FillOrder}
var f: FillPrefix<Int> = Prefix<Int>.filling(2, order: FillOrder.Forward)
f.set(0, 3)
f.set(1, 4)
print(f.fold(0..2))
