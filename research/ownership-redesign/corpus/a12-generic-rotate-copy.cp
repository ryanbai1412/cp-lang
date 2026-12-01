// expect: ok
// idiom: A12
fn rot<T: Copy>(mut xs: List<T>):
    let x = xs[0]
    xs[0] = xs[1]
    xs[1] = x
var a = [1, 2]
rot(mut a)
print(a)
