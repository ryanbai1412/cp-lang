// expect: ok, output "1 2\n3 6"
// rule: 05.10.14
var k = 1
let xs = [1, 2]
let v = xs.map(x => x * k)
print(v.collect())
k = 3
print(v.collect())
