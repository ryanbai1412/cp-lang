// expect: E0403
// rule: 05.3.8
// Even a mutable grid gives a named read lend. A var cannot upgrade it.
domain R = 0..3
domain C = 0..4
var g: [R, C]Int = 0
var row = g[R(1)]
row[C(2)] = 7 // <- here
print(g[R(1)])
