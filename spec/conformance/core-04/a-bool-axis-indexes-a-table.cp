// expect: ok, output "2 1"
// rule: 04.2.29
// `Bool` is an index shape (decisions 2.16, 18.3): `[V, Bool]T` is a table and `for b in Bool` walks it; only `domain V = e` over a value of `Bool`s has no positions.
domain V = 0..3
var dp: [V, Bool]Int = 0
for v in V:
    for b in Bool: dp[v, b] += if b: 2 else: 1
print(dp[V(1), true], dp[V(2), false])
