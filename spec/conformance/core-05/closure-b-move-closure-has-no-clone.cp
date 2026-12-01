// expect: E0606
// rule: 05.10.16
// gap: move closures (decision 768) are not implemented yet
let xs = [1, 2]
let f = move () => xs.len
let g = f.clone() // <- here
