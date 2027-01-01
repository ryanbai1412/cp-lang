// expect: E0606
// rule: 08.1.7
// Reversal needs an explicit implementation (decision 599).
use std.algebra.{Reversible}
fn reverse<T: Reversible>(x: T) -> T = x.rev()
let r = reverse((x: 1)) // <- here
print(r.x)
