// expect: E0606
// rule: 08.2.13
// A tuple of integers at the call does not supply a missing field bound in the body.
fn dbl<T>(a: T) -> T = T(x * 2 for x in fields(a)) // <- here
print(dbl((1, 5)))
