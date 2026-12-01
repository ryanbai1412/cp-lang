// expect: ok
// idiom: A5
var a = [1, 2, 3, 4]
let w = a[1..3]
print(w.sum())
a[1] = 9
print(a)
