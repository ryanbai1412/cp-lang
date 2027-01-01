// expect: E0601
// rule: 04b.1.12 05.8.2
domain V = 0..3
var g: [V, V]Int = 0
let i = V(0)
let j = V(1)
swap(mut g.rows[i], mut g.rows[j]) // <- here
