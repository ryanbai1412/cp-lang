// expect: ok, output "1 1"
// engines: next
use std.algebra.{Folds}
fn whole<T, M: Folds<T>>(m: M, xs: List<T>) -> M.Acc = m.acc_monoid().id
let c = Monoid<Int>(1, (a, b) => a * b).commutative()
let r: List<1..=9> = []
print(whole(c, [2, 3]), whole(c, r))
