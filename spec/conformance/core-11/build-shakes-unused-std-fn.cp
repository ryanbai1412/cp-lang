// expect: ok
// rule: 11.2.4
// cpp: readable
// has: "// each"
// has: "// zip"
// lacks: "// merge_sorted"
use std.seq.{merge_sorted}
for (a, b) in zip([1, 2], [3, 4]):
    print(a + b)
