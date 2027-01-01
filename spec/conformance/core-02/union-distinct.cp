// expect: E0301
// rule: 02.9.6
domain A = 4..6
domain B = 1..=3
domain C = A + B
let x: C = A(4) // <- here
print(x.ord)
