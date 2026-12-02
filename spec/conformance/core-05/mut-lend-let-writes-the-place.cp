// expect: ok, output "3"
// rule: 05.3.7
// A `mut` lend bound by `let` names the place: `p = 3` writes `a[0]`.
var a = [1, 2]
let p = mut a[0]
p = 3
print(a[0])
