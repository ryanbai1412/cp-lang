// expect: E0204
// rule: 08.2.1
// engines: next
// A where bound is on a type parameter or a type: `nope` is neither, so it is unknown.
fn f<T>(a: T) -> Int where nope: Show = 0  // <- here
assert f(1) == 0
