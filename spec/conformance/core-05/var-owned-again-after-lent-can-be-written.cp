// expect: ok, output "7"
// rule: 05.3.8
// gap: binding kinds and `mut` re-lends (decision 757) are not implemented yet
// A `var` holds what was last assigned: once it holds an owned value again, it can be written.
domain V = 1..=3
let a = [V] v => Int(v)
var b: [V]Int = a[..]
b = [V] _ => 1
b[V(1)] = 5
print(b.sum())
