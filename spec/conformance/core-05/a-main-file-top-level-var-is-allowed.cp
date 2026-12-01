// expect: ok, output "3"
// rule: 05.11.2
// A top-level `var` is allowed in the program's main file; fns may update it.
var total = 0
fn add(x: Int):
    total += x
add(1)
add(2)
print(total)
