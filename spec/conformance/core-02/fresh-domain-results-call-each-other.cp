// expect: E0204
// rule: 02.9.7
struct S<V, P>:
    at: [P]V
fn a(k: Int) -> S<Int, _>:
    if k > 3:
        return b(k - 1) // <- here
    domain P = 0..k
    S<Int, P>([P] _ => 7)
fn b(k: Int) -> S<Int, _>:
    if k > 3:
        return a(k - 1)
    domain Q = 0..k
    S<Int, Q>([Q] _ => 8)
print(a(5).at.len)
