// expect: E0606
// rule: 08.2.13
// Each field of `Ms` meets the trait at the matching field of `T`: `and` is no `FromOp<Int>`.
use std.algebra.FromOp
fn width<Ms, T>(ms: Ms, t: T) -> Int where fields(Ms): FromOp<fields(T)> = 1
print(width((+, and), (1, 2)))  // <- here
