// expect: ok, output "8 2 3"
// rule: 05.6.5
var xs = [[1, 2]]
xs.at(0).push(3)
xs.at(0)[0] = 8
print(xs.at(0))
