// expect: ok, output "31623\n7"
// rule: 08.2.4
// A value parameter read as a value is an `Int`, members included: `P.isqrt` is its getter.
use std.mod.Mod
fn cut<P>(x: Mod<P>) -> Int = P.isqrt + 1
fn root<const N: Int>() -> Int = N.isqrt
print(cut(Mod<1_000_000_007>(3)))
print(root<50>())
