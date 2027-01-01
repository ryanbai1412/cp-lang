// expect: E0301
// rule: 01.8.5
domain R = 0..2
domain K = 0..2
let cells: [R, R][K]Int = [K] _ => 0
print(cells[R(0), R(1), R(1)]) // <- here
