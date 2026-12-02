// expect: ok, output "5"
// rule: 05.10.16
// A struct holding a closure clones normally: its derived `Clone` copies the fn field and
// clones the rest, so the copy's list grows alone.
struct Op(f: (Int, Int) -> Int, xs: List<Int>)
let a = Op((x, y) => x + y, [1, 2])
var b = a.clone()
b.xs.push(3)
print(b.f(a.xs.len, b.xs.len))
