// expect: E0606
// rule: 08.2.13
// engines: next
// `where fields(P): Eq` asks every field of the struct a call passes to meet `Eq`: `f` is a
// fn value, so the call says so, naming the field.
struct P(a: Int, f: (Int) -> Int)
fn same<P>(a: P, b: P) -> Bool where fields(P): Eq:
    for (x, y) in fields(a, b):
        if x != y: return false
    true
let p = P(1, x => x)
assert same(p, p)  // <- here
