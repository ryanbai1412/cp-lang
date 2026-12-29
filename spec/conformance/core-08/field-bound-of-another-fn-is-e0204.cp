// expect: E0204
// rule: 08.2.13
// engines: next
// Only the `fields` walk makes a where bound field-wise: `nope(T): Eq` names an ordinary fn.
fn nope<T>(a: T) -> Int = 0
fn f<T>(a: T) -> Int where nope(T): Eq = 0  // <- here
assert f(1) == 0
