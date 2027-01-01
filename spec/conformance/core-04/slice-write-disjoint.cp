// expect: ok, output "1 2 1 2"
// rule: 05.8.2 07.4.2
var a = [1, 2, 3, 4]
a[2..] = a[..2]
print(a)
