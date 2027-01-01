// expect: E0305
// rule: 07.4.5
let a = [1, 2, 3, 4, 5]
let w = a[1..4]
let end = 4
print(w[2..][end]) // <- here
