// expect: ok, output "1 none\n1 1"
// rule: 05.7.4 05.6.5
// A `yields lends` walk's item is lent: putting it in a yield and then in `prev` moves nothing.
fn with_prev<T>(xs: List<T>) -> yields lends(xs) (?T, T):
    var prev: ?T = None
    for x in xs:
        yield (prev, x)
        prev = x
let a = [[1], [2]]
for (p, x) in with_prev(a):
    if let q = p: print(x.len, q.len)
    else: print(x.len, "none")
