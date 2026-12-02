// expect: E0602
// rule: 05.11.1
// A parameter is lent with no copy (R4): `f` writing the global it was passed from would
// change what `xs` reads, so the call is rejected; `f(a.clone())` passes a copy.
var a = [1, 2, 3]
fn f(xs: List<Int>) -> Int:
    a[0] = 9
    return xs[0]
print(f(a), a[0]) // <- here
