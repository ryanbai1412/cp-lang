// expect: E0405
// rule: 02.6.1 05.6.3
// A mutable loan does not make a fixed field assignable.
use std.marks.Arena
struct Node:
    var pair: (Int, Int)
var a = Arena<Node>()
let i = a.alloc(Node((1, 2)))
a.at(i).pair.0 = 3  // <- here
