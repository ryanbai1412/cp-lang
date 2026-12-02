// expect: E0608
// rule: 05.7.11
// Only a read parameter lends what a struct built as its argument wraps; a `var` parameter owns it, so `xs` moves in.
struct B:
    n: Int
    xs: List<Int>
fn keep(var b: B) -> Int = b.xs.len
let xs = [1, 2]
print(keep(B(3, xs)), xs.len) // <- here
