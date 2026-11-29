// expect: E0601
// rule: R05.8.2
// An argument to an optional parameter is lent like any other (R4), so passing `a` there and `mut a` in the same call is two ways into one place.
fn g(mut xs: List<Int>, a: ?List<Int> = None) -> Int:
    xs.push(9)
    (a ?? []).len
var a = [1, 2, 3]
print(g(mut a, a: a), a.len)
