// expect: E0203
// has: "`push_back` is spelled `push`: `w.push(3)`"
// C++'s `push_back` names `push` on any value a list literal builds, and on a type's own `push`.
use std.window.{Window}
var a = [1]
a.push(2)
var w = Window<Int>(max)
w.push_back(3)  // <- here
print(a, w.len)
