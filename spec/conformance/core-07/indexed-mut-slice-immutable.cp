// expect: E0403
// rule: 07.5.11
fn write(mut xs: IndexedMut<Int, Int>):
    for i in xs.keys: xs[i] = 1
let a = [1, 2, 3]
write(mut a[1..]) // <- here
