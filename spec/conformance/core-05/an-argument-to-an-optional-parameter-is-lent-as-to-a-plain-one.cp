// expect: ok, output "3 3 3\n4 4"
// rule: R05.4.4 R05.5.1
// A parameter is lent (R4), an optional one too: `f(a: a)` reads `a` for the call, and the caller keeps using it.
fn f(a: ?List<Int> = None) -> Int = (a ?? []).len
fn g<T>(xs: List<T>, extra: ?List<T> = None) -> Int = xs.len + (extra ?? []).len
let a = [1, 2, 3]
print(f(a: a), f(a), a.len)
let b = [4]
print(g(a, extra: b), a.len + b.len)
