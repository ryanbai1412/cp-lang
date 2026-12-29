// expect: ok, output "0 -9223372036854775807\n3 5\n2"
// rule: 08.2.13
// engines: next
// `fields(Ms): FromOp<fields(T)>` pairs the k-th field of `Ms` with the k-th of `T`: walks of
// values of both, in step, are checked once.
use std.algebra.FromOp
use std.algebra.Monoid
fn identity_of<M: FromOp<F>, F>(m: M) -> F = Monoid<F>.of(m).id
fn op_of<M: FromOp<F>, F>(m: M, x: F, y: F) -> F = Monoid<F>.of(m).op(x, y)
fn ids<Ms, T>(ms: Ms) -> T where fields(Ms): FromOp<fields(T)> =
    T(identity_of(m) for m in fields(ms))
fn ops<Ms, T>(ms: Ms, a: T, b: T) -> T where fields(Ms): FromOp<fields(T)> =
    T(op_of(m, x, y) for (m, x, y) in fields(ms, a, b))
fn count<Ms, T>(ms: Ms, a: T, b: T) -> Int where fields(Ms): FromOp<fields(T)>:
    var n = 0
    for (m, x, y) in fields(ms, a, b):
        let z = op_of(m, x, y)
        n += 1
    n
let t: (Int, Int) = ids((+, max))
print(t)
let u: (Int, Int) = ops((+, max), (1, 5), (2, 3))
print(u)
print(count((+, max), (1, 5), (2, 3)))
