// expect: ok
// idiom: A12
fn rot<T>(mut xs: List<T>):
    xs.swap(0, 1)
var a = [[1], [2]]
rot(mut a)
print(a[0])
