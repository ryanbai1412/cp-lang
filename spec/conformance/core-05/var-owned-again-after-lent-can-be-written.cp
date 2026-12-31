// expect: ok, output "7"
// rule: 05.3.8
// A `var` holds what was last assigned: once it holds an owned value again, it can be written.
domain V = 1..=3
let a = [V] v => Int(v)
fn borrow(xs: [V]Int) -> lends [V]Int = xs
var b: [V]Int = borrow(a)
b = [V] _ => 1
b[V(1)] = 5
print(b.sum())
