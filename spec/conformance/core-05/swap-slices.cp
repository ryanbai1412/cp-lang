// expect: ok, output "4 5 3 1 2\n7 8\n6"
// rule: 04b.1.12 05.8.2
var a = [1, 2, 3, 4, 5]
swap(mut a[0..2], mut a[3..5])
print(a)
var b = [6]
var c = [7, 8]
swap(mut b, mut c)
print(b)
print(c)
