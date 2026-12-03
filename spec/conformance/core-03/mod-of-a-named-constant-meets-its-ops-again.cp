// expect: ok, output "24 14 28"
// rule: 03.5.1
// `Mod<P>` with `P` a named constant: every use of an operator meets `Add`, `Mul` and the
// rest, not only the first, so `num *= ..` then `den *= ..` both multiply.
const P = 998_244_353
type Z = Mod<P>
var num: Z = 1
var den: Z = 1
for i in 0..4:
    num *= i + 1
    den *= 2
let s = den + den - Z(4)
print(num, s * Z(1) / Z(2), den - Z(4) + den)
