// expect: E0601
// rule: R07.9.11
// gap: entries (decision 749) are not implemented yet
var a = [5, 9, 2]
let m = a.max()!
a[0] = 100 // <- here
print(m)
