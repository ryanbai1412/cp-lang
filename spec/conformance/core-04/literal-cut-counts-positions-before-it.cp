// expect: ok, output "5 3\n0 3 7"
// rule: 04.2.18 04.2.16 04.4.30
// A literal cut of a declared domain is the one `Int` makes that number, whatever the base; an
// integer range's literal cut is the cut before that position.
use std.prefix.{prefix_fold}
domain V = 1..=4
var pre: [V.cuts]Int = 0
pre[2] = 5
let c: V.cuts = 3
print(pre[V.cuts(2)], Int(c))
var a: [1..=4]Int = 0
a[1] = 3
a[2] = 4
let p = prefix_fold(+, a)
print(p[1], p[2], p[3])
