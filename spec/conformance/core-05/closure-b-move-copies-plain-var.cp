// expect: ok, output "2"
// rule: 05.10.15
// `move` copies `k` when the closure is made; this is the explicit snapshot.
var k = 1
let f = move (x: Int) => x * k
k = 5
print(f(2))
