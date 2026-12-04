// expect: E0602
// rule: 05.3.6
// `r` reads the row `a[0]` lends, so writing a cell of `a` before `r`'s last read is a
// write while it is lent; `a[0].clone()` would own a copy.
var a = [[1, 2], [3, 4]]
let r = a[0]
a[0][0] = 9  // <- here
print(r[0])
