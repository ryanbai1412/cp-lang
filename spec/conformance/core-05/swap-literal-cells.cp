// expect: ok, output "3 1"
// rule: 05.8.2
var a = [1, 2, 3]
swap(mut a[0], mut a[2])
print(a[0], a[2])
