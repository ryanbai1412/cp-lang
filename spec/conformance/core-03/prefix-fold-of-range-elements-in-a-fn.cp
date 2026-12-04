// expect: ok, output "0 1 3 6"
// rule: 03.1.7
// The same fold over a range-typed parameter: its accumulator is the monoid's `Int`.
use std.prefix.{prefix_fold}
fn sums(a: [3]1..=10):
    print(prefix_fold(Monoid(0, (x, y) => x + y), a))
sums([1, 2, 3])
