// expect: ok, output "3"
// rule: 05.10.18
// gap: `-> lends` in fn types isn't parsed yet
// A `lends` fn type hands out borrows of the closure's captures with no copy.
var adj = [[1, 2], [3]]
fn total(f: Int -> lends List<Int>) -> Int = f(0).len + f(1).len
print(total(v => adj[v]))
