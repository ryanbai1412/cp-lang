// expect: ok
// rule: 05.6.3
// cpp: readable
// has: "l0.f0.f0[l7].f0"
// has: "l0.f0.f0[l7].f1"
// has: "l19.f0.f0[l22].f0"
// has: "l19.f0.f0[l23].f0"
// lacks: "cpl_lent<S1>"
// lacks: "cpl_clone(l3.v)"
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
