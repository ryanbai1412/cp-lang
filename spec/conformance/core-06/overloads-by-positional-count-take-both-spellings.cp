// expect: ok, output "5 3\n1 2\n2 0"
// rule: 06.1.6
// A method whose count of positional parameters a call does not fit is passed over: `b.take()`
// is `Bx`'s own, `b.take(2)` the trait's, and `xs.take(2)` passes over List's move-out `take()`
// (decision 728).
trait Tk:
    fn take(self, k: Int) -> Int
struct Bx(n: Int):
    fn take(mut self) -> Int = n
impl Tk for Bx:
    fn take(self, k: Int) -> Int = n + k
var b = Bx(3)
print(b.take(2), b.take())
var xs = [1, 2, 3]
print(xs.take(2))
var ys = [4, 5]
print(ys.take().len, ys.len)
