// expect: E0401
// rule: 05.6.3
let a = [1, 2, 3, 4]
let middle = 1..3
a[middle][2] = 100 // <- here
