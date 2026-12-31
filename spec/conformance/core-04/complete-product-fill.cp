// expect: ok, output "6 9 4"
// rule: 04.2.11
domain R = 1..=2
domain C = 0..3
domain P = (R, C)
fn corner(t: [P]Int) -> Int = t[R(2), C(2)]
var a: [R, C]Int = [P]4
a[R(2), C(2)] = 9
print(a.len, corner(a), a[R(1), C(2)])
