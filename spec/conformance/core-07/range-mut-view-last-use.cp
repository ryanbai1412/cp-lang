// expect: ok, output "4\n1 3 2"
// rule: 07.1.5 05.7.5
var a = [3, 1, 2]
let v = a[0..2]
print(v.sum())
a[0..2].sort()
print(a)
