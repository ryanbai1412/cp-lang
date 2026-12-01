// expect: E0603
// rule: 05.10.2
// `xs` is used after the lambda is made, so the lambda captures it by reference and can't be returned.
fn f() -> (() -> Int):
    let xs = [1, 2]
    let g = () => xs.len
    print(xs.len)
    g // <- here
