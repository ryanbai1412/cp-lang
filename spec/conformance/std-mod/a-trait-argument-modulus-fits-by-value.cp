// expect: ok, output "1 1"
// rule: 08.2.4
// A trait argument holding a constant fits by value: `impl Tag<Mod<7>> for Int` is the impl
// `5.tag(y)` with `y: Mod<P>` and `P = 7` calls, directly and through a bound (decision 688).
use std.mod.{Mod}
const P = 7
trait Tag<U>:
    fn tag(self, u: U) -> Int
impl Tag<Mod<7>> for Int:
    fn tag(self, u: Mod<7>) -> Int = 1
fn f<U, T: Tag<U>>(x: T, u: U) -> Int = x.tag(u)
let y: Mod<P> = Mod<P>(3)
print(5.tag(y), f(5, y))
