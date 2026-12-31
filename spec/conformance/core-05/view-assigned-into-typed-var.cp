// expect: ok, output "3 9"
// rule: 05.7.8
// A borrowed whole table fits a typed variable whose lifetime is inside the source's.
domain V = 1..=3
let a = [V] v => Int(v) + 1
var b: [V]Int = [V] _ => 0
fn borrow(xs: [V]Int) -> lends [V]Int = xs
b = borrow(a)
print(b.len, b.sum())
