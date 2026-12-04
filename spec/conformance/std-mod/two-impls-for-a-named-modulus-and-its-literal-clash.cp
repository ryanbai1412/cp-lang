// expect: E0202
// rule: 08.1.2
// `Mod<P>` with `P = 7` is `Mod<7>`, so impls for both are two impls for one type: constants
// are read by value where impls meet too (decision 688).
use std.mod.{Mod}
const P = 7
trait Tag:
    fn tag(self) -> Int
impl Tag for Mod<P>:
    fn tag(self) -> Int = 1
impl Tag for Mod<7>: // <- here
    fn tag(self) -> Int = 2
print(Mod<7>(3).tag())
