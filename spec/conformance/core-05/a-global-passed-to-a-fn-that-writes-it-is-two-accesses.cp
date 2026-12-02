// expect: E0602
// rule: 05.11.1
// `f` writes `g` through top-level state, so its call accesses `g` itself (R10), and
// also reads the `g` lent to `xs`; one of the two writes it.
var g = [1, 2]
fn f(xs: List<Int>) -> Int:
    g.push(3)
    xs.len
print(f(g)) // <- here
