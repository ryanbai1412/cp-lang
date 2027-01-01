// expect: E0602
// rule: 07.1.5 05.7.5
fn change(mut xs: IndexedMut<Int, Int>):
    xs[0] = 9
var a = [3, 1, 2]
let v = a[0..2]
change(mut a[0..2]) // <- here
print(v.sum())
