// expect: ok, output "3"
// rule: 05.3.7 05.7.7
// gap: binding kinds and `mut` re-lends (decision 757) are not implemented yet
// After `q`'s last use, `p` is usable again.
var a = [1, 2]
let p = mut a[0]
let q = mut p
q += 1
p += 1
print(a[0])
