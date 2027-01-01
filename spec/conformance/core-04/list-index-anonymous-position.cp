// expect: ok, output "2\n3\n4"
// rule: 04.3.4
let n = 3
let a: [1..=n]Int = 0
let xs = [1, 2, 3, 4]
for i in a.keys: print(xs[i])
