// expect: E0606
// rule: 08.1.9
// Two blanket impls that each ask the other's trait meet neither: `Int: Tr` leads back to
// itself through `Tr2` and no impl for `Int` ends it (decision 724).
trait Tr:
    fn v(self) -> Int
trait Tr2:
    fn w(self) -> Int
impl<T: Tr2> Tr for T:
    fn v(self) -> Int = self.w()
impl<T: Tr> Tr2 for T:
    fn w(self) -> Int = self.v()
fn need<T: Tr>(t: T) -> Int = t.v()
print(need(3))  // <- here
