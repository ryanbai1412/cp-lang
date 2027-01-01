// expect: ok
// rule: 05.6.3
// cpp: readable
// has: "[&](S1&"
// has: ".f0 = INT64_C(9);"
// has: ".f1, INT64_C(0)) = INT64_C(7);"
// lacks: "[&](S1 "
// Writing a field through the explicit lender is a store into the slot in C++, never a copy of the node.
use std.marks.Arena
struct Node:
    var v: Int
    var kids: List<Int>
var a = Arena<Node>()
let i = a.alloc(Node(v: 1, kids: [2, 3]))
a.at(i).v = 9
a.at(i).kids[0] = 7
a.at(i).v += 1
print(a.at(i).v)
