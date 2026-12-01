// expect: ok
// note: x is lent; (x, x) holds two read lends of it (R05.5.3)
// idiom: A12
fn twice<T>(x: T) -> (T, T) = (x, x)
print(twice([3]).0)
