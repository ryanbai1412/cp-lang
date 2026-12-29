// expect: ok, output "15000000002455653100 3000000000000000000"
// rule: 04.4.34
fn tri(k: Int) -> I128 = I128(k) * (k + 1) / 2
let n: 0..=10 = 3
let wide: I128 = n
print(tri(5477225575), wide * 1000000000000000000)
