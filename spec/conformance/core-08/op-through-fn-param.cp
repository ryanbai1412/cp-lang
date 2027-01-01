// expect: ok, output "0 1 YES 4 1"
// rule: 08.2.3
use std.algebra.{FromOp}
fn ident<T, M: FromOp<T>>(x: T, f: M) -> T = Monoid<T>.of(f).id
fn both<T, M: FromOp<T>>(x: T, f: M) -> T = Monoid<T>.of(f).op(Monoid<T>.of(f).id, x)
print(ident(0, +), ident(0, *), yes(ident(0, min) == Int.MAX), both(4, *), both(1, max))
