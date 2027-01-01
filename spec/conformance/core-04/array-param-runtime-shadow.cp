// expect: E0302
// rule: 04.2.25
// has: "the range bounds refer to different bindings"
let n: Int = read()
fn length(xs: [0..n]Int) -> Int = xs.len
fn g(n: Int) -> Int:
    let a = [0..n] i => i
    length(a) // <- here
print(g(2))
