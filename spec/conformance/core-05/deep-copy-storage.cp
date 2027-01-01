// expect: E0606
// rule: 05.2.4
// Wrapping a list does not make it Copy.
struct Boxed<T>(value: T)
fn twice<T: Copy>(x: T) -> (T, T):
    let y = x
    (y, x)
let a = Boxed(Boxed(Boxed([3])))
let b = Boxed(Boxed(Boxed(a)))
let c = Boxed(Boxed(Boxed(b)))
let (x, y) = twice(c)  // <- here
