// expect: E0203
// has: "`size` is spelled `len`: `w.len`"
// C++'s `size()` names `Sized`'s `len`, a getter, on any sized value, a std `Window` too.
use std.window.{Window}
var w = Window<Int>(max)
w.push(3)
print(w.size())  // <- here
