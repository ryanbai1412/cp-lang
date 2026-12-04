// expect: ok, output "2 4 4"
// input: "3\n"
// rule: 04.3.4
// `List<[0..n]Int>.default()` declares the `0..n` axis before `default` runs, and the arrays
// pushed later share it.
let n: 1..=10 = read()
var x = List<[0..n]Int>.default()
x.push([0..n].filled(4))
x.push([0..n] i => i * i)
print(x.len, x[0][n - 1], x[1][n - 1])
