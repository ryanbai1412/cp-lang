// expect: ok, output "-2=5, 7=70"
// engines: next
use std.hashmap.{FlatMap}
var m = FlatMap(0)
m.set(7, 70)
m.set(-2, 5)
print(m)
