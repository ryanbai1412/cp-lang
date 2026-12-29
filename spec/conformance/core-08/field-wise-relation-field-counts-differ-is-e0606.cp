// expect: E0606
// rule: 08.2.13
// A field-wise relation pairs the two types' fields one by one, so their counts must agree.
use std.algebra.FromOp
fn width<Ms, T>(ms: Ms, t: T) -> Int where fields(Ms): FromOp<fields(T)> = 1
print(width((+, max), (1, 2, 3)))  // <- here
