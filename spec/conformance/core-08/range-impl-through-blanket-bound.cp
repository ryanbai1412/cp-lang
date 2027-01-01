// expect: ok, output "0 18"
// rule: 08.4.5
// A blanket impl forwarding an associated type needs the actual input of the inner bound.
use std.algebra.{MaxSub, Folds}
trait Reduce<T>:
    type Cell
    fn id(self) -> Self.Cell
impl<T, M: Folds<T>> Reduce<T> for M:
    type Cell = M.Acc
    fn id(self) -> M.Acc = self.acc_monoid().id
fn identity<T, M: Reduce<T>>(op: M, sample: T) -> M.Cell = op.id()
let a = identity(+, MaxSub.of(7))
let b: 1..=9 = 9
let c: Int = identity(+, b)
print(a.try_best ?? 0, c + b + b)
