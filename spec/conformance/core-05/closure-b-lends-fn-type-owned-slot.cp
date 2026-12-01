// expect: E0603
// rule: 05.10.18
// gap: fn types don't carry `lends` yet; the result is silently copied
// An owned fn type promises an owned result, so a lambda lending `adj[v]` doesn't fit it.
var adj = [[1, 2], [3]]
fn size_at(f: Int -> List<Int>, v: Int) -> Int = f(v).len
print(size_at(v => adj[v], 0)) // <- here
