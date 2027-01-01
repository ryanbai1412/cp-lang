// expect: E0403
// rule: 04b.1.12 05.4.3
domain V = 0..3
let g: [V, V]Int = 0
reverse(mut g.cols[V(1)]) // <- here
