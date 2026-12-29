// expect: E0209
// rule: 08.2.4
// engines: next
// A `const` worked out by a fn whose local's type names it waits on itself.
use std.mod.{Mod}
fn f() -> Int:
    let x: Mod<P> = Mod(3)
    x.v + 5
const P = f() // <- here
print(P)
