// expect: E0602
// rule: 05.7.7
// While `p` lends `a` `mut`, `a` can't be touched except through `p`, not even read.
var a = [1, 2]
let p = mut a[0]
print(a.len) // <- here
p += 1
