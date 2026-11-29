// expect: ok, output "0 2 4\n1 2 3\n3\n3"
// rule: 08.1.4
// A builtin type named as a receiver calls a self-less fn of a trait it implements, also when the trait has an associated type its one impl fixes: `Int.span(..)`, `U64.span(..)`, `U64.mk(3)`.
use std.ranges.{Discrete}
trait Mk:
    type R
    fn mk(a: Int) -> Self.R
impl Mk for U64:
    type R = Int
    fn mk(a: Int) -> Int = a
print(List(Int.span(0, 5, false, 2)))
print(List(U64.span(U64(1), U64(3), true, 1)))
print(U64.mk(3))
print(U64.span(U64(1), U64(3), true, 1).len)
