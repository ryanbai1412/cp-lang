// expect: ok
// idiom: A12
fn pop0<T>(mut xs: List<T>) -> T:
    let n = xs.len
    xs.swap(0, n - 1)
    xs.pop()!
var a = [[1], [2]]
print(pop0(mut a))
