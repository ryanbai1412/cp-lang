// expect: E0403
// rule: 05.3.6
// `var ys = xs` with `xs` lent re-lends it, same sources, no copy: writing through `ys` would write the caller's list.
fn f(xs: List<Int>) -> Int:
    var ys = xs
    ys.push(1) // <- here
    ys.len
print(f([1]))
