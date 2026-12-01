// expect: ok, output "1\n5"
// rule: 05.10.1
// A `var` capture is never a snapshot: the second call sees `k = 5`.
var k = 1
let f = (x: Int) => x * k
print(f(1))
k = 5
print(f(1))
