// expect: E0602
// rule: R07.9.11
var a = [5, 9, 2]
let m = a.max()!
a[0] = 100 // <- here
print(m)
