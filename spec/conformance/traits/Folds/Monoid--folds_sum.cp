// expect: ok, output "NO YES YES NO"
// engines: next
use std.algebra.{Folds}
fn adds<T, M: Folds<T>>(m: M, xs: List<T>) -> Bool = m.folds_sum()
let r: List<1..=9> = [1]
print(yes(adds(Monoid<Int>(0, (a, b) => a + b), [1])), yes(adds(+, [1])), yes(adds(+, r)), yes(adds(max, r)))
