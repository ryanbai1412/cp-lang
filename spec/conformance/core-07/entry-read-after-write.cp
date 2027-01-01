// expect: E0602
// rule: R07.9.11
var a = [3, 7]
let last = a.last!
a[0] = last // <- here
print(last)
