// expect: ok, output "1 none\n1 1"
// rule: 05.7.4 05.6.5
// A walk through a bound's `yields lends` method (`Seq.iter`) lends its item like a plain fn's.
fn with_prev<S: Seq<T>, T>(xs: S) -> yields lends(xs) (?T, T):
    var prev: ?T = None
    for x in xs:
        yield (prev, x)
        prev = x
let a = [[1], [2]]
for (p, x) in with_prev(a):
    if let q = p: print(x.len, q.len)
    else: print(x.len, "none")
