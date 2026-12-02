// expect: ok, output "1\n 1 1 5\n998244352 1"
// rule: 02.1.2
// A local two items of one tuple read is moved into one and copied into the other, so
// neither item takes it away from the other.
use std.poly.{gcd_poly}
fn f(n: Int) -> (List<Int>, List<Int>, List<Int>, List<Int>):
    let one: List<Int> = [1]
    let zero: List<Int> = []
    let q: List<Int> = [n]
    let step = (zero, one.clone(), one, q)
    print(step.1.len)
    step
print(f(5))
type Z = Mod<998_244_353>
let a: List<Z> = [2, -3, 1]
let b: List<Z> = [3, -4, 1]
print(gcd_poly(a, b))
