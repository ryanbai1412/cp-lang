// expect: E0602
// rule: R05.5.3
// The same call on a `List<Str>` lends `xs` through `T`, which is a heap value there (decision
// 758): only the signature decides, so the body's clone does not free `xs`.
fn heads<T: Clone>(xs: List<T>) -> List<T>:
    var out: List<T> = []
    out.push(xs[0].clone())
    out
var xs = ["a"]
let hs = heads(xs)
xs.push("b") // <- here
print(hs[0], xs.len)
