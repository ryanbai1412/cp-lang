// expect: ok, output "12 12 24 1000000006\nyes no"
// rule: 08.2.4
// `Mod<MOD>` and `Mod<1_000_000_007>` are one type however the modulus is written, so an
// operator between them, or with a fold's result (whose `Acc` holds the value), finds `Mul`,
// and `in` finds a set of the other spelling's `Contains`.
use std.mod.{Mod}
const MOD = 1_000_000_007
type Z = Mod<MOD>
let z: Mod<MOD> = Mod<MOD>(4)
let w: Mod<1_000_000_007> = Mod<1_000_000_007>(3)
let xs: List<Z> = [Z(2), Z(3)]
print(z * w, w * z, Z(4) * xs.fold(*), (Z(1) - w * Mod<1e9 + 7>(0) - Z(2)).v)
var s: Set<Mod<1_000_000_007>> = Set()
s.insert(xs.fold(*))
print(if Z(6) in s: "yes" else: "no", if Z(5) in s: "yes" else: "no")
