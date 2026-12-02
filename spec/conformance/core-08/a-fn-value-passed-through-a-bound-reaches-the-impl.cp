// expect: ok, output "6 3 16"
// rule: 08.2.3
// A fn value given to a trait's fn called through a bound reaches the impl's fn, and a closure
// the impl stores in its result keeps the fn values it was built over.
struct Act<T>(f: T -> lends T, m: Monoid<T>)
trait Mk<T>:
    fn mk(self, var over: Monoid<T>, twice: Bool) -> Act<T>
    fn run(self, g: T -> T, x: T) -> T = g(x)
struct K
impl<T> Mk<T> for K:
    fn mk(self, var over: Monoid<T>, twice: Bool) -> Act<T> where T: Add:
        if twice: return Act(x => x + x, over)
        Act(x => x, over)
fn of<A: Mk<Int>>(a: A, twice: Bool) -> Act<Int> = a.mk(Monoid<Int>.of(+), twice)
fn ran<A: Mk<Int>>(a: A, g: Int -> Int, x: Int) -> Int = a.run(g, x)
let a = of(K(), true)
print(a.f(3), of(K(), false).f(3), ran(K(), x => a.m.op(x, 10), 6))
