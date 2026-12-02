// expect: E0602
// rule: 05.11.1
// `f` calls `w`, which writes `a`, so the call of `f` writes `a` (R10) while `xs` reads it.
var a = [1, 2, 3]
fn w():
    a[0] = 9
fn f(xs: List<Int>) -> Int:
    w()
    return xs[0] + xs.len
print(f(a), a[0]) // <- here
