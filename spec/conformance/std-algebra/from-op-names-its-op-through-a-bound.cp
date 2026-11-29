// expect: ok, output "YES NO YES NO\nMax Min none"
// `multiplies()` and `extreme()` answer from the op's own `FromOp` impl through a bound (decision 738).
use std.algebra.{Extreme, FromOp}
fn m<M: FromOp<Int>>(op: M) -> Bool = op.multiplies()
fn s<M: FromOp<Int>>(op: M) -> Bool = op.sums()
fn e<M: FromOp<Int>>(op: M) -> Str:
    if let x = op.extreme(): return if x == Extreme.Max: "Max" else: "Min"
    "none"
print(yes(m(*)), yes(m(+)), yes(s(+)), yes(s(max)))
print(e(max), e(min), e(+))
