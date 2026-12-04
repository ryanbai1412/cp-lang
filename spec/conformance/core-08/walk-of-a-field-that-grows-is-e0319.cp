// expect: E0319
// rule: 08.2.13
// engines: next
// `a` walks its argument's fields and hands each, boxed, to `b`, which walks it and calls `a`
// with it boxed again: each walk is checked at the types it is called at, and those grow
// without end, so link says so through the chain `a` → `b`.
struct Box<T>(v: T)
fn a<T>(x: T, n: Int) -> Int:  // <- here
    var k = 0
    for f in fields(x): k += b(Box(f), n)
    k
fn b<U>(y: U, n: Int) -> Int:
    var k = 0
    for _ in fields(y): k += 1
    if n == 0: return k
    k + a(Box(y), n - 1)
print(a(Box(1), 3))
