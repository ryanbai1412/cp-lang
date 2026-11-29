// expect: ok, output "YES NO 5 6"
use std.algebra.FromOp
fn s<M: FromOp<Int>>(op: M) -> Bool = op.sums()
fn ap<M: FromOp<Int>>(op: M) -> Int = op.monoid().op(2, 3)
print(yes(s(+)), yes(s(*)), ap(+), ap(*))
