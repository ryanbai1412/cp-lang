// expect: ok, output "ok"
// rule: 08.2.13
// engines: next
// A generic caller meets a field-wise bound by stating it too; a concrete call meets it field
// by field.
struct Q(a: Int, b: Str)
fn same<T>(a: T, b: T) -> Bool where fields(T): Eq:
    for (x, y) in fields(a, b):
        if x != y: return false
    true
fn both<U>(a: U, b: U) -> Bool where fields(U): Eq = same(a, b)
let x = same(Q(1, "s"), Q(1, "s"))
let y = both(Q(1, "s"), Q(2, "s"))
assert x and not y
print("ok")
