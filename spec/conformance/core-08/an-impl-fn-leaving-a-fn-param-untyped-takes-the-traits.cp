// expect: ok, output "6 2"
// rule: 08.1.2
// An untyped fn parameter of an impl's fn is the trait's, closures and all (decision 785).
trait Ap:
    fn ap(self, g: Int -> Int) -> Int

struct B(n: Int)

impl Ap for B:
    fn ap(self, g) = g(n)

fn go<S: Ap>(s: S) -> Int = s.ap(k => k * 3)

print(go(B(2)), B(1).ap(k => k + 1))
