// expect: ok, output "1 1\n1 1"
// rule: 05.11.1
// input: "2\n"
let xs = [1]
@!multitest
let ys = xs
print(xs[0], ys[0])
