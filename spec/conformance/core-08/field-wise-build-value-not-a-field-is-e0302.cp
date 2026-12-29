// expect: E0302
// rule: 08.2.13
// engines: next
// A field-wise build's one value fills every field, so it must be a field's type, not `Int`.
struct P(a: Int, b: Str)
fn ones<T>() -> T where fields(T): Read = T(1 for _ in fields(T)) // <- here
let p: P = ones()
print(p.a)
