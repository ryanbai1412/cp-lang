// expect: ok, output "2"
// rule: R05.7.8
// R05.7.8 inside a lambda: the lambda returns a view of its own local.
// Decision 759: the closure only reads the local and is made at its last use, so it moves in.
fn go() -> Int:
    let f = () =>
        var xs = [[1], [2]]
        let g = () => xs.len  // captures xs by reference
        g
    let h = f()
    h()
print(go())
