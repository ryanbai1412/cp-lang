// expect: E0204
// rule: 02.9.7
// has: "calls itself"
struct S<V, P>:
    at: [P]V
fn mk(k: Int) -> S<Int, _>:
    if k > 3:
        return mk(k - 1) // <- here
    domain P = 0..k
    S<Int, P>([P] _ => 7)
print(mk(5).at.len)
