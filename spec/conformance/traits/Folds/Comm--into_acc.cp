// expect: ok, output "4 10"
// engines: next
use std.algebra.{Folds}
fn first<T: Clone, M: Folds<T>>(m: M, xs: List<T>) -> M.Acc = m.into_acc(xs[0].clone())
let c = Monoid<Int>(0, (a, b) => a + b).commutative()
let r: List<1..=9> = [9]
print(first(c, [4]), first(c, r) + 1)
