// expect: ok, output "-3 -30\n1 10\n4 40"
// engines: next
use std.bag.{SortedMap}
var m: SortedMap<Int, Int> = SortedMap()
for k in [-3, 1, 4, 6]: m[k] = k * 10
for (k, v) in m.range(..5): print(k, v)
