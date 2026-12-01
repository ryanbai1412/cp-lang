// expect: error E0602
// idiom: R2
var a = [1, 2, 3]
let w = a[0..2]
a[0] = 5
print(w.sum())
