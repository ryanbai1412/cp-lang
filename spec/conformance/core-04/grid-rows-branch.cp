// expect: E0601
// rule: 04b.1.12 05.8.2
domain V = 0..3
var g: [V, V]Int = 0
let i = V.first!
let j = V.last!
if i != j:
    swap(mut g.rows[i], mut g.rows[j])
swap(mut g.rows[i], mut g.rows[j]) // <- here
