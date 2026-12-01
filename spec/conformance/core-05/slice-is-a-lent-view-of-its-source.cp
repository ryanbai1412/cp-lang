// expect: E0602
// rule: 05.6.4
// Slicing is a `lends` fn: `w` is a lent value, so its source can't grow while `w` is used.
var a = [1, 2, 3]
let w = a[0..2]
a.push(4) // <- here
print(w.len)
