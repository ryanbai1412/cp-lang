// expect: E0602
// rule: 05.3.4
// `let p = mut a[1]` is a `mut` lend of `a`: while `p` is used, `a` can't be read whole.
var a = [1, 2, 3]
let p = mut a[1]
print(a) // <- here
p += 1
