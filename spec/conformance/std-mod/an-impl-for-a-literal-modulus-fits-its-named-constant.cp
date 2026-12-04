// expect: ok, output "1 1"
// rule: 08.2.4
// An impl written for `Mod<7>` is the one `Mod<P>` with `P = 7` takes, by a method call and
// through a bound alike: impl lookup compares a constant argument by its value (decision 688).
use std.mod.{Mod}
const P = 7
trait Tag:
    fn tag(self) -> Int
impl Tag for Mod<7>:
    fn tag(self) -> Int = 1
fn f<T: Tag>(x: T) -> Int = x.tag()
let x: Mod<P> = Mod<P>(3)
print(x.tag(), f(x))
