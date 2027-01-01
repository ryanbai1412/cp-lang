// expect: ok, output "0 7 8 0"
// rule: 07.4.2
var xs = [0, 0, 0, 0]
let middle = 1..3
xs[middle] = [7, 8]
print(xs)
