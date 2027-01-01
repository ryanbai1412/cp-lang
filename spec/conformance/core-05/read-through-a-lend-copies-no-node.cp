// expect: ok
// rule: 05.6.3
// cpp: readable
// has: ".f0.f0["
// has: "].f0;"
// has: "].f1)"
// has: "].f0,"
// has: "].f0)"
// lacks: "cpl_lent<"
// Both direct reads and the two fields of n come from the arena slot.
use std.marks.{Arena, Id}
struct N:
    var l: Int
    var big: List<Int>
fn sum(a: Arena<N>, i: Id<N>) -> Int:
    let n = a.get(i)
    n.l + n.big.len
var a = Arena<N>()
let i = a.alloc(N(1, [2, 3]))
print(a.at(i).l + a.get(i).l, sum(a, i))
