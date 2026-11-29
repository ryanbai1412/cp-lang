// expect: ok, output "1 2 0 7 0 3 0 9"
// rule: 06.4.3
// A record of domains draws field by field in declaration order, so it consumes the `rand` stream as old cpl did (decisions 702, 709).
let r = gen<(to: 1..=4, w: 1..=9, z: 0..=1)>()
let (a, b, c, d, e) = gen<(0..=9, 0..=9, 0..=9, 0..=9, 0..=9)>()
print(r.to, r.w, r.z, a, b, c, d, e)
