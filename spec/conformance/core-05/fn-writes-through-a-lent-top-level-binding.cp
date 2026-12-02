// expect: E0403
// rule: 05.11.1
// A fn reads top-level state lent: `var b = g` lends `g`, and writing through `b` is E0403.
var g = [1, 2]
fn f():
    var b = g
    b.push(3) // <- here
f()
print(g.len)
