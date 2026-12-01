// expect: ok, output "3 3"
// rule: 05.2.4
// `T: Copy` makes `T` plain in a generic body, so binding `x` leaves it usable.
fn twice<T: Copy>(x: T) -> (T, T):
    let y = x
    (y, x)
print(twice(3))
