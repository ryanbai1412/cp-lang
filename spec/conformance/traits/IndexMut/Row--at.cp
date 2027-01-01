// expect: ok, output "9 0"
// engines: next
domain R = 1..3
domain C = 4..7
var g: [R, C]Int = 0
g[R(2)].at(C(6)) = 9
print(g[R(2), C(6)], g[R(2), C(4)])
