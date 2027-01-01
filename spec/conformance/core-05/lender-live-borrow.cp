// expect: E0602
// rule: 05.7.7
// A projected write must respect a live read of the node.
use std.marks.Arena
struct N:
    var v: Int
    var xs: List<Int>
var a = Arena<N>()
let i = a.alloc(N(1, [2]))
let n = a.get(i)
a.at(i).v = 3  // <- here
print(n.xs)
