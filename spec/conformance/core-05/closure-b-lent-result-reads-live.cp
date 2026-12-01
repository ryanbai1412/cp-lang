// expect: ok, output "2\n3"
// rule: 05.10.2
// Each call lends `adj` again, so a write between calls is seen by the next one.
var adj = [[1, 2], [3]]
let nb = (v: Int) => adj[v]
print(nb(0).len)
adj[0].push(9)
print(nb(0).len)
