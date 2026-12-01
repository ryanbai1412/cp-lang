// expect: E0603
// rule: 05.10.18
// gap: `-> lends` in fn types isn't parsed yet
// `f(0)` borrows the parameter `f`, so returning it needs `lends(f)` on the result.
fn first(f: Int -> lends List<Int>) -> List<Int> = f(0) // <- here
var adj = [[1, 2], [3]]
print(first(v => adj[v]).len)
