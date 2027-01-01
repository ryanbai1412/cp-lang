// expect: E0301
// rule: 04.2.18 04.4.11
domain R = 1..=3
domain C = 0..3
let g: [R, C]Int = 1
let i = read<Int>()
print(g[i, ..].sum()) // <- here
