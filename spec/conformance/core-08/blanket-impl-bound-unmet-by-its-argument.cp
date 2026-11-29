// expect: E0606
// rule: 08.1.9
// `impl<T: Tr> Tr for Wrap<T>` gives `Wrap<Int>` no `Tr`: `Int` has none (decision 724).
trait Tr:
    fn v(self) -> Int
struct Wrap<T>(x: T)
impl<T: Tr> Tr for Wrap<T>:
    fn v(self) -> Int = x.v() + 1
fn need<T: Tr>(t: T) -> Int = t.v()
print(need(Wrap(3)))  // <- here
