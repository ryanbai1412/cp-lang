// expect: ok, output "3 1 1"
// rule: 01.6.1
// A constant's value never reads what the fns naming it put in a global's closure set:
// working out `V`'s end runs the top level, and `hung` reads `P` through `Z`.
const P = 1000000007
type Z = Mod<P>
fn hung(inside: List<Z>) -> List<Z>:
    var f = inside.clone()
    if f.len == 1: f.push(Z(0))
    f[1] += 1
    f
let n = 3
domain V = 1..=n
let m = V.map(v => Int(v)).max()!
print(m, hung([Z(1)]))
