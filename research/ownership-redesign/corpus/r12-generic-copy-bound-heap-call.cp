// expect: error E0606
// idiom: A12
fn twice<T: Copy>(x: T) -> (T, T) = (x, x)
print(twice([3]).0)
