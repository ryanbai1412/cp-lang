// expect: ok, output "1 0 0 5 | 0 2"
// rule: 01.6.1
// `var a, b: T = v` gives each name its own `v`, an array fill included, so writing one leaves
// the other as it was.
type Z = Mod<7>
var a, b, c: Z = 0
a += 1
var at, above: [1..=3]Int = 0
at[2] = 5
above[3] = 2
print(a, b, c, at[2], "|", at[3], above[3])
