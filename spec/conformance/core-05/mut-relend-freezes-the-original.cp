// expect: E0602
// rule: 05.3.7 05.7.7
// `q` re-lends `p` mutably; `p` can't be used until `q`'s last use.
var a = [1, 2]
let p = mut a[0]
let q = mut p
p += 1 // <- here
q += 1
