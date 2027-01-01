// expect: ok, output "7 0"
// engines: next
domain R = 1..3
domain C = 4..7
var g: [R, C]Int = 0
g[.., C(5)][R(2)] = 7
print(g[R(2), C(5)], g[R(1), C(5)])
