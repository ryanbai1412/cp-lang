// expect: ok, output "1 2 3"
// rule: 08.1.2
// Each default belongs to its own trait, including the last parameterized one.
trait A:
    fn a(self) -> Int = 1
trait B:
    fn b(self) -> Int = 2
trait C<T>:
    fn c(self, x: T) -> lends(x) T = x
struct Box<T>(x: T)
impl<T> A + B + C<T> for Box<T>
fn call<S: C<Int>>(s: S) -> Int = s.c(3)
let s = Box(0)
print(s.a(), s.b(), call(s))
