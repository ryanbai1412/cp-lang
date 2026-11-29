// expect: E0204
// rule: 02.9.7
struct S<V, P>:
    at: [P]V
fn a(k: Int) -> S<Int, _>:
    return b(k - 1) // <- here
fn b(k: Int) -> S<Int, _>:
    return a(k - 1)
print(a(5).at.len)
