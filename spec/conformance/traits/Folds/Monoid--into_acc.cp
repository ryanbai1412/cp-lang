// expect: ok, output "4 10"
// engines: next
use std.algebra.{Folds}
fn first<T: Clone, M: Folds<T>>(m: M, xs: List<T>) -> M.Acc = m.into_acc(xs[0].clone())
let m = Monoid<Int>(0, (a, b) => a + b)
let r: List<1..=9> = [9]
print(first(m, [4]), first(m, r) + 1)
