// expect: R0401
// rule: 07.4.2
var a = [1, 2, 3]
a[..1] += [4, 5] // <- here
print(a)
