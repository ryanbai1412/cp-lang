// expect: ok, output "a 2"
// rule: R05.5.3
// A result lends from its signature alone: `T` is bound from the list's type, not from lent
// items, so the owned result lends nothing and `xs` is free to change while `hs` is used
// (decision 763). The body clones because `xs[0]` is lent.
fn heads<T: Clone>(xs: List<T>) -> List<T>:
    var out: List<T> = []
    out.push(xs[0].clone())
    out
var xs = ["a"]
let hs = heads(xs)
xs.push("b")
print(hs[0], xs.len)
