// expect: ok, output "5 9"
// engines: next
use std.algebra.{Folds}
fn whole<T: Clone, M: Folds<T>>(m: M, xs: List<T>) -> M.Acc = m.acc_monoid().op(m.acc_monoid().id, m.into_acc(xs[0].clone()))
let m = Monoid<Int>(0, (a, b) => a + b)
let r: List<1..=9> = [9]
print(whole(m, [5]), whole(m, r))
