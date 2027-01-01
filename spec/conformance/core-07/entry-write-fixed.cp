// expect: E0401
// rule: R07.9.11
let vals = [3, 1, 2]
vals.max()! += 1 // <- here
