// expect: ok, output "3 2 1"
// Unary `+` is the number it is written on (spec/core/01 §precedence, decision 98).
var c = Counter([1, 2, 1])
c.add(1, +1)
let x = +(4 - 2)
print(c[1], x, +1)
