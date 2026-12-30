// expect: E0204
// rule: 08.2.13
// engines: next
// `fields(U)` walks a type parameter of the fn; `U` is none.
fn f<T>(a: T) -> Int where fields(U): Eq = 0  // <- here
assert f(1) == 0
