// expect: ok, output "1 2"
// rule: 08.1.2
// `Mod<P>` with `P = 5` and `Mod<7>` are two types, so an impl for each never meets the other.
use std.mod.{Mod}
const P = 5
trait Tag:
    fn tag(self) -> Int
impl Tag for Mod<P>:
    fn tag(self) -> Int = 1
impl Tag for Mod<7>:
    fn tag(self) -> Int = 2
print(Mod<5>(3).tag(), Mod<7>(3).tag())
