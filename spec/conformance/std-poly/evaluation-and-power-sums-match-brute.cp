// expect: ok, output "ok\n2 3 5\n9 16\n2 3 5"
use std.poly.{chirp_z, sample_points_shift, power_sums, lagrange_at}
type Z = Mod<998_244_353>
for n in [1, 5, 40, 90]:
    let p = [Z((i * 13 + 7) % 31) for i in 0..n]
    for r in [Z(0), Z(1), Z(3), Z(998_244_352)]:
        let cz = chirp_z(p, r, n + 5)
        var x = Z(1)
        for k in 0..n + 5:
            assert cz[k] == eval(p, x)
            x = x * r
    for c in [Z(0), Z(2), Z(n), Z(1000), Z(998_244_350)]:
        let sp = sample_points_shift(p, c, 70)
        for k in 0..70: assert sp[k] == lagrange_at(p, c + Z(k))
    let ps = power_sums(p, 80)
    var sums = List.filled(81, Z(0))
    for x in p:
        var t = Z(1)
        for k in 0..=80:
            sums[k] += t
            t *= x
    assert ps == sums
print("ok")
let a: List<Z> = [1, 1]
print(chirp_z(a, Z(2), 3))
let ys: List<Z> = [0, 1, 4]
print(sample_points_shift(ys, Z(3), 2))
let xs: List<Z> = [1, 2]
print(power_sums(xs, 2))
