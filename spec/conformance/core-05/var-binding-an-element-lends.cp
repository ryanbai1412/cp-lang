// expect: E0403
// rule: 05.3.6 05.3.8
// `var r = xs[0]` lends the element, so pushing through `r` is the error; `xs[0].clone()` copies.
var xs = [[1], [2]]
var r = xs[0]
r.push(5) // <- here
print(xs[0].len, r.len)
