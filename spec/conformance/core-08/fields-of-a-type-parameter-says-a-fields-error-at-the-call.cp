// expect: E0606
// rule: 08.2.13
// engines: next
// A field-wise bound a concrete call misses is said at that call, naming the field; the generic
// callers between, which state the bound, say nothing.
struct P(a: Int, f: (Int) -> Int)
fn same<T>(x: T, y: T) -> Bool where fields(T): Eq:
    var ok = true
    for (u, v) in fields(x, y):
        if u != v: ok = false
    ok
fn mid<T>(x: T) -> Bool where fields(T): Eq = same(x, x)
fn top<T>(x: T) -> Bool where fields(T): Eq = mid(x)
let p = P(1, (k) => k)
if top(p): print(1)  // <- here
if mid(p): print(2)
