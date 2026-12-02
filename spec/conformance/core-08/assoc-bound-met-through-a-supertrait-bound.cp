// expect: ok, output "5"
// rule: 08.1.1
// A generic impl may answer `type Out: Base<Int>` with its parameter `S: Sub<Int>`, as `Sub<T>: Base<T>`.
trait Base<T>:
    fn n(self) -> Int

trait Sub<T>: Base<T>:
    fn m(self) -> Int

trait Holds:
    type Out: Base<Int>
    fn out(var self) -> Self.Out

struct A(x: Int)

impl Base<Int> for A:
    fn n(self) -> Int = x

impl Sub<Int> for A:
    fn m(self) -> Int = 2 * x

struct W<S>(s: S)

impl Holds for W<S: Sub<Int>>:
    type Out = S
    fn out(var self) -> S = s

fn total<T: Holds>(t: T) -> Int = t.out().n()

print(total(W(A(5))))
