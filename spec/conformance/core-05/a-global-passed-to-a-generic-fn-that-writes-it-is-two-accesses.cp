// expect: E0602
// rule: 05.11.1
// Judged once on the generic body, before link: whatever `T` is, `f` writes `g`, so
// passing `g` to it is two accesses in one call, one of them a write (R10).
var g = [1, 2]
fn f<T>(xs: List<T>) -> Int:
    g.push(3)
    xs.len
print(f(g)) // <- here
