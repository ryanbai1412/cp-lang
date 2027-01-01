// expect: ok
// rule: 05.6.3
// cpp: readable
// has: "[&](S1&"
// has: ".f0, INT64_C(4))"
// has: ".f1, INT64_C(1))"
// lacks: "[&](S1 "
// A `mut self` call through the explicit lender runs on the slot in C++, never on a copy of the node.
use std.marks.Arena
struct C:
    var n: Int
    fn bump(mut self, by: Int):
        n += by
struct Node:
    var kids: List<Int>
    var c: C
var a = Arena<Node>()
let i = a.alloc(Node([1], C(0)))
a.at(i).kids.push(4)
a.at(i).c.bump(1)
print(a.at(i).kids, a.at(i).c.n)
