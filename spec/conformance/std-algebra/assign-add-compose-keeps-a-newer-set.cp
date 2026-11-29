// expect: ok, output "5 7 14"
// rule: std.algebra.AssignAddAction 01.7.1
use std.algebra.{assign_add}
let a = assign_add.action(Monoid<Int>.of(+), false)
let set5: (set: ?Int, add: Int) = (set: Some(5), add: 0)
let add2: (set: ?Int, add: Int) = (set: None, add: 2)
print(a.apply(a.compose(set5, add2), 10, 1), a.apply(a.compose(add2, set5), 10, 1), a.apply(a.compose(add2, add2), 10, 1))
