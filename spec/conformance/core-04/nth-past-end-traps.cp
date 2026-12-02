// expect: R0101
// rule: 04b.1.4
let a = [5, 6, 7, 8]
let w = a[1..3]
let k = 2
print(w.nth(k)) // <- here
