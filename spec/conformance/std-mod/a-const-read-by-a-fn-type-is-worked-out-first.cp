// expect: ok, output "10"
// rule: 08.2.4
// A `const` that calls a fn whose parameter type names another `const` reads that one's value first.
use std.mod.{Mod}
const P = 7
fn f(x: Mod<P>) -> Int = x.v
const Q = f(Mod(3)) + P
print(Q)
