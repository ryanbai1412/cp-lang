// expect: ok, output "ok"
use std.poly.{bostan_mori, transposed_mul, pow_mod_poly, inv}
type Z = Mod<998_244_353>
fn mulmod(a: List<Z>, b: List<Z>, m: List<Z>) -> List<Z>:
    let d = m.len - 1
    var c = List.filled(a.len + b.len, Z(0))
    for i in 0..a.len:
        for j in 0..b.len: c[i + j] += a[i] * b[j]
    for i in (d..c.len).rev:
        let f = c[i] / m[d]
        for j in 0..=d: c[i - d + j] -= f * m[j]
    [c[i] for i in 0..d]
for n in [1, 5, 40, 90]:
    let p = [Z((i * 13 + 7) % 31) for i in 0..n]
    let q = [Z(1)] + [Z((i * 5 + 2) % 17) for i in 1..n + 3]
    for k in [0, 1, 7, 150]:
        let iq = inv(q, k + 1)
        var want = Z(0)
        for i in 0..=k:
            if i < p.len: want += p[i] * iq[k - i]
        assert bostan_mori(p, q, k) == want
    let b = [Z((i * 3 + 1) % 11) for i in 0..(n + 1) / 2]
    let tm = transposed_mul(p, b)
    assert tm.len == p.len - b.len + 1
    for i in 0..tm.len:
        var s = Z(0)
        for j in 0..b.len: s += p[i + j] * b[j]
        assert tm[i] == s
    let m = [Z((i * 7 + 3) % 19) for i in 0..min(n, 20)] + [Z(2)]
    var acc = [Z(1)] + List.filled(m.len - 2, Z(0))
    let base = mulmod(p, [Z(1)], m)
    for k in 0..12:
        assert pow_mod_poly(p, k, m) == acc
        acc = mulmod(acc, base, m)
print("ok")
