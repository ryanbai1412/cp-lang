// expect: ok, output "7"
// rule: 06.1.4 08.1.4
// A two-argument lambda still selects the binary impl when both arities exist.
trait Choose<T>:
    fn eval(self, x: T) -> Int
impl<T> Choose<T> for T -> Int:
    fn eval(self, x: T) -> Int = 0
impl<T> Choose<T> for (T, T) -> Int:
    fn eval(self, x: T) -> Int = self(x, x)
fn choose<T, F: Choose<T>>(x: T, f: F) -> Int = f.eval(x)
print(choose((3, 4), (a, b) => a.0 + b.1))
