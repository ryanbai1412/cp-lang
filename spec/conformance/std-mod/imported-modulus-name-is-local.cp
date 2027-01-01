// expect: ok, output "8"
// rule: 08.2.4
use std.mod.{Mod}
fn f(x: Mod<7>) -> Int = x.v + 5
const P = f(Mod(3))
print(P)
