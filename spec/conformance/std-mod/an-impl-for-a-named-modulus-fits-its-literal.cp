// expect: ok, output "1 1"
// rule: 08.2.4
// An impl written for `Mod<P>` with `P = 7` is the one `Mod<7>` takes: the constant in the
// impl's own head is read by its value too (decision 688).
use std.mod.{Mod}
const P = 7
trait Tag:
    fn tag(self) -> Int
impl Tag for Mod<P>:
    fn tag(self) -> Int = 1
fn f<T: Tag>(x: T) -> Int = x.tag()
let x: Mod<7> = Mod<7>(3)
print(x.tag(), f(x))
