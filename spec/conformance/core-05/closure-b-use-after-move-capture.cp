// expect: E0608
// rule: 05.10.15
// gap: move closures (decision 768) are not implemented yet
let xs = [1, 2]
let f = move () => xs.len
print(xs.len) // <- here
