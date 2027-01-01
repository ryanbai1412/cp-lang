// expect: R0101
// rule: 04a.9.1
let a = [10, 20, 30]
let w = a[..].drop(1)
var i = 0
print(w[i]) // <- here
