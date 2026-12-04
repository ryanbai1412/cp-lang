// expect: ok, output "0 1 998244352\n998244352 0 998244352\n0 998244352 499122177\n0 1 2305843009213693950\n0 0"
// rule: std.mod.Mod.new
// Arithmetic hands `Mod` a value it has already reduced, and `new` still reduces any `Int`: the
// edges of both, for a modulus whose products fit an `Int` and one whose products need 128 bits.
type Z = Mod<998244353>
let top = Z(998244352)
print(top + Z(1), top * top, Z(0) - Z(1))
print(Z(-1), Z(-998244353), Z(-998244354))
print(-Z(0), -Z(1), Z(2) ** -1)
type W = Mod<2305843009213693951>
let wtop = W(2305843009213693950)
print(wtop + W(1), wtop * wtop, W(-1))
print(Mod<1>(5) + Mod<1>(-3), Mod<1>(7) * Mod<1>(9))
