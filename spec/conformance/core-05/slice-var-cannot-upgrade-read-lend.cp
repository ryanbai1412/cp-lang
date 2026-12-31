// expect: E0403
// rule: 05.3.8
fn write(mut a: IndexedMut<Int, Int>):
    a[1] = 10
let a = [1, 2, 3]
var w = a[1..]
write(mut w) // <- here
print(a)
