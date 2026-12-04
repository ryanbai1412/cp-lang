// expect: ok, output "left right"
// engines: next
use std.grid.{Dir4}
print(Dir4.left, Dir4.up.cw)
