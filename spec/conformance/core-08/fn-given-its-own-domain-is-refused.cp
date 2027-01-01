// expect: E0319
// rule: 08.2.10 08.2.13
// engines: next
// `f` declares `D` and calls itself with one of its values, so its instance at `D` would need a
// new copy of `D` on each call: link refuses it there and makes nothing after it, so the walk
// `a` → `b` that grows without end, which only a later instance reaches, is not reported.
struct Box<T>(v: T)
fn a<T>(x: T, n: Int) -> Int:
    var k = 0
    for f in fields(x): k += b(Box(f), n)
    k
fn b<U>(y: U, n: Int) -> Int:
    var k = 0
    for _ in fields(y): k += 1
    if n == 0: return k
    k + a(Box(y), n - 1)
fn f<T: Domain>(x: T, n: Int) -> Int:  // <- here
    domain D = 0..n
    if n == 0: return x.ord + a(Box(1), 3)
    f(D(0), n - 1)
domain W = 0..3
print(f(W(1), 2))
