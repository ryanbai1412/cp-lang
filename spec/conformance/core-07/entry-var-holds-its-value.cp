// expect: ok, output "5 1\n7 1\n9"
// rule: R06.4.12
// A `var` with no written type holds what an entry reads as, so it takes plain values later; `??`
// and `T(e)` read an entry as its value too (decision 806).
type Z = Mod<998244353>
var best = [1, 2].max()!
best = 5
let e = [1, 2].max()!
print(best, e.key)
let zs: List<Z> = []
print(zs.first ?? 7, Int("13".first!) - Int('0'))
print(Int([4, 9].max()!))
