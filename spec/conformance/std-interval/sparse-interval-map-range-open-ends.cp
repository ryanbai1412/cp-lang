// expect: ok, output "-5 -2 0\n-2 1 1\n1 5 0\n-5 -2 0\n-2 1 1\n1 3 0\n0 1 1\n1 5 0"
// rule: std.interval.SparseIntervalMap.range
// An end of `r` left out is the map's own end, negatives included: `..` is every run, `..=2`
// runs from `lo` through 2 and `0..` from 0 to `hi` (decision 812).
use std.interval.{SparseIntervalMap}
var m = SparseIntervalMap(-5, 5, 0)
m.assign(-2..1, 1)
for p in m.range(..): print(p.range.l, p.range.r, p.val)
for p in m.range(..=2): print(p.range.l, p.range.r, p.val)
for p in m.range(0..): print(p.range.l, p.range.r, p.val)
