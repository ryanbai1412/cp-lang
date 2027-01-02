// expect: E0608
// rule: 05.11.1
@!multitest
let xs = [1]
let ys = xs
print(xs, ys) // <- here
