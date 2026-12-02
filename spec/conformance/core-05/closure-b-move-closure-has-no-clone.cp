// expect: E0606
// rule: 05.10.16
let xs = [1, 2]
let f = move () => xs.len
let g = f.clone() // <- here
