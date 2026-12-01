// expect: ok, output "3"
// rule: 05.10.2
// `h` is made at `xs`'s last use, but `g` still holds `xs` by reference, so `xs` stays put and both closures read it (decision 759).
fn f() -> Int:
    let xs = [1, 2]
    let g = () => xs.len
    let h = () => xs[0]
    g() + h()
print(f())
