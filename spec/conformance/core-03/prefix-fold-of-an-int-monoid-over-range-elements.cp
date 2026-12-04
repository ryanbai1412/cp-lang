// expect: ok, output "0 10 20 30\n30"
// rule: 03.1.7
// A `Monoid<Int>` folds range elements as `Int`s, as the bare operators do.
use std.prefix.{prefix_fold}
let a: [3]1..=10 = [10, 10, 10]
print(prefix_fold(Monoid(0, (x, y) => x + y), a))
print(a.fold(Monoid(0, (x, y) => x + y).commutative()))
