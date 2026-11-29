// expect: ok, output "5 4 4"
use std.algebra.Op
fn f<O: Op<Int>>(o: O) -> Int = o.op(2, 3)
fn h<O: Op<Int>>(o: O) -> O.Fold = o.lift(4)
let by_monoid: Int = h(+)
print(f(+), by_monoid, h((a: Int, b: Int) => a + b) ?? 0)
