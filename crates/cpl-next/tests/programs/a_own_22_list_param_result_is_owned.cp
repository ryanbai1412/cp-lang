// expect: ok, output "1 2"
// rule: R05.5.3
// A result lends through a type parameter only where it is not plain at the call (decision 758):
// `heads` on a `List<Int>` keeps an `Int`, which lends nothing, so `xs` is free to change while
// `hs` is used.
fn heads<T: Clone>(xs: List<T>) -> List<T>:
    var out: List<T> = []
    out.push(xs[0].clone())
    out
var xs = [1]
let hs = heads(xs)
xs.push(2)
print(hs[0], xs.len)
