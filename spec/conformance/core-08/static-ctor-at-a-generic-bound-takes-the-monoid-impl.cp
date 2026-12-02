// expect: ok, output "9 5"
// rule: 08.1.9
// A static fn returning `Tree<M.Fold>` under `M: Op3<E>` gets the bare operator's `Monoid<E>` impl (`Fold = E`) and a closure's fn-type impl (`Fold = ?E`) once `a` gives `E` (decision 456, Q6). The `List` field takes the mapped view materialized with `List(..)`, the only allocation step (R07.2.11).
trait Op3<T>:
    type Fold
    fn lift(self, var x: T) -> Self.Fold
impl<T> Op3<T> for Monoid<T>:
    type Fold = T
    fn lift(self, var x: T) -> T = x
impl<T> Op3<T> for (T, T) -> T:
    type Fold = ?T
    fn lift(self, var x: T) -> ?T = Some(x)
struct Tree<F>(xs: List<F>):
    pub fn new<M: Op3<E>, E>(op: M, var a: List<E>) -> Tree<M.Fold> = Tree([op.lift(x) for x in a.drain()])
let t = Tree.new(+, [4, 5])
let u = Tree.new((p: Int, q: Int) => p + q, [4, 5])
let s: Int = t.xs[0] + t.xs[1]
print(s, u.xs[1]!)
