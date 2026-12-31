// expect: ok, output "bee 2\ncat 3 b\n2 ant 1 bee 2\nbee 2\ncat 3\n3 -5 0 1"
// rule: std.bag.SortedMap.range
// A `SortedMap.range` over `Str` keys lends its ends, so `lo` is still there after it, and an
// end left out is open: `..` is every key and `..2` takes the negatives too (decision 812).
use std.bag.{SortedMap, SortedSet}
var m: SortedMap<Str, Int> = SortedMap()
m.set("ant", 1)
m.set("bee", 2)
m.set("cat", 3)
let lo = "b"
print(m.range(lo..).each().collect(), lo)
print(m.range(.."c").len, m.range(..).first!, m.range(..="bee").last!)
for (k, v) in m.range("b".."d"): print(k, v)
let s = SortedSet.of([-5, 0, 1, 7])
print(s.range(..2).len, s.range(..2).collect())
