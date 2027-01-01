// expect: ok, output "3 3"
// rule: 05.2.4
// Both generic Copy and the concrete ownership walk see through all 18 fields.
struct Boxed<T>(value: T)
fn twice<T: Copy>(x: T) -> (T, T):
    let y = x
    (y, x)
let a = Boxed(Boxed(Boxed(3)))
let b = Boxed(Boxed(Boxed(a)))
let c = Boxed(Boxed(Boxed(b)))
let d = Boxed(Boxed(Boxed(c)))
let e = Boxed(Boxed(Boxed(d)))
let f = Boxed(Boxed(Boxed(e)))
let (x, y) = twice(f)
let p = x.value.value.value.value.value.value.value.value.value
let q = y.value.value.value.value.value.value.value.value.value
print(p.value.value.value.value.value.value.value.value.value, q.value.value.value.value.value.value.value.value.value)
