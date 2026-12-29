// expect: E0606
// rule: 08.2.13
// engines: next
// A generic caller's parameter has fields of no known type, so passing it on to a fn that bounds
// them needs the same `where fields(U): Eq`.
fn same<T>(a: T, b: T) -> Bool where fields(T): Eq:
    for (x, y) in fields(a, b):
        if x != y: return false
    true
fn both<U>(a: U, b: U) -> Bool = same(a, b)  // <- here
struct Q(a: Int)
assert both(Q(1), Q(1))
