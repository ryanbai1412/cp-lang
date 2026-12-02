// expect: E0608
// rule: 05.10.15
// `move` takes `xs` over when the closure is made; reading it after is a use after move.
fn mk() -> (() -> Int):
    let xs = [1, 2, 3]
    let f = move () => xs.len
    print(xs.len) // <- here
    f
print(mk()())
