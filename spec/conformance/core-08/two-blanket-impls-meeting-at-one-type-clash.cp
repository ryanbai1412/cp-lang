// expect: E0202
// rule: 08.1.2
// Two blanket impls are one rank, and `W` has both bounds, so their heads meet at `W` and
// the later is E0202.
trait Base:
    fn b(self) -> Int
trait Other:
    fn o(self) -> Int
trait Tr:
    fn t(self) -> Int
struct W(n: Int)
impl Base for W:
    fn b(self) -> Int = n
impl Other for W:
    fn o(self) -> Int = n
impl<T: Base> Tr for T:
    fn t(self) -> Int = self.b()
impl<T: Other> Tr for T: // <- here
    fn t(self) -> Int = self.o()
print(W(3).t())
