// expect: E0403
// rule: 05.3.2
// A `var` is written only while it holds an owned value: once given a view of `xs` it may be read or reassigned, not pushed to.
fn f(xs: List<Int>) -> Int:
    var ys = xs.clone()
    ys = xs
    ys.push(1) // <- here
    ys.len
print(f([1]))
