// expect: ok, output "0 3"
// rule: 08.1.2
// `W` meets both `Tr` impls: the blanket one through `W: Base`, and its own. The impl with a
// written head is the top rank and is chosen, with no E0202; `V` has only the blanket one.
trait Base:
    fn b(self) -> Int
trait Tr:
    fn t(self) -> Int
struct W(n: Int)
struct V(n: Int)
impl Base for W:
    fn b(self) -> Int = n
impl Base for V:
    fn b(self) -> Int = n
impl<T: Base> Tr for T:
    fn t(self) -> Int = self.b()
impl Tr for W:
    fn t(self) -> Int = 0
print(W(3).t(), V(3).t())
