// expect: E0602
// rule: 05.3.6 05.7.6
// gap: binding kinds and `mut` re-lends (decision 757) are not implemented yet
// A read re-lend of a `mut` lend freezes it for writes while the read lives.
var a = [[1], [2]]
let p = mut a[0]
let r = p
p.push(3) // <- here
print(r.len)
