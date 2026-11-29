// expect: E0606
// rule: 08.2.13
// engines: next
// What fails in an instance's walk is said at the concrete call, naming the field; a second call
// of the same instance, through a generic caller, says nothing more.
struct P(a: Int, f: (Int) -> Int)
fn same<T>(x: T, y: T) -> Bool:
    var ok = true
    for (u, v) in fields(x, y):
        if u != v: ok = false
    ok
fn mid<T>(x: T) -> Bool = same(x, x)
fn top<T>(x: T) -> Bool = mid(x)
let p = P(1, (k) => k)
if top(p): print(1)  // <- here
if mid(p): print(2)
