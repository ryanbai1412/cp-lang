// expect: ok
// rule: 05.6.3
// cpp: readable
// has: "[&](S1&"
// has: ".f0 = INT64_C(9);"
// has: ".f1, INT64_C(0)) = INT64_C(7);"
// lacks: "[&](S1 "
// Writing a field through the indexed lender is a store into the slot in C++, never a copy of the node.
use std.marks.Arena
struct Node:
    var v: Int
    var kids: List<Int>
var a = Arena<Node>()
let i = a.alloc(Node(v: 1, kids: [2, 3]))
a[i].v = 9
a[i].kids[0] = 7
a[i].v += 1
print(a[i].v)
