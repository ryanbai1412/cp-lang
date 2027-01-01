// expect: E0401
// rule: 05.3.3 04b.1.12
// Mutating a cell through a fresh row requires a writable grid.
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = 0
g[R(1)].at(C(0)) = 2 // <- here
print(g[R(1)])
