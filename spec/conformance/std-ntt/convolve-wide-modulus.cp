// expect: ok, output "YES"
// A modulus above 2^31 requires three NTT primes and Garner's CRT.
type Q = Mod<3_000_000_017>
let qa: List<Q> = [Q(3_000_000_016 - i * 999_983) for i in 0..150]
let qb: List<Q> = [Q(i * 7_368_787 + 2) for i in 0..97]
var expected = List.filled(qa.len + qb.len - 1, Q(0))
for i in 0..qa.len:
    for j in 0..qb.len: expected[i + j] += qa[i] * qb[j]
print(yes(convolve(qa, qb) == expected))
