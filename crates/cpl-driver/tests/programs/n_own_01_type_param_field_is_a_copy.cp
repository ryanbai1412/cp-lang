// expect: ok, output "15 abab"
// rule: R05.2.2
// A field whose type is a type parameter is a heap value in the generic body (R05.2.4), so a
// result built from it is a `.clone()` and does not borrow the struct it was read from.
struct Pair<T>(a: T, op: (T, T) -> T)
fn fold<T: Clone>(x: T, k: Int, p: Pair<T>) -> T:
    let m = Pair(p.a, p.op)
    var acc = m.a.clone()
    for i in 0..k: acc = m.op(acc, x)
    acc
print(fold(5, 3, Pair(0, (a, b) => a + b)), fold("ab", 2, Pair("", (a, b) => a + b)))
