// here: 4
// C++'s `greater<>()` (self-run mistakes): "expected a value after `<`", and a fix that removed only the `>`.
fn size<T>(xs: List<T>) -> Int = xs.len
print(size<>([3, 1, 2]))  // <- here
