// expect: ok, output "6 9 16"
struct M<T>(pub n: Int):
    f: ?(Int -> Int) = None
    fn prod(a: M<T>, b: M<T>) -> M<T> = M<T>(a.n * b.n)
impl Mul for M<T>:
    fn mul(a, b) -> M<T> = M<T>.prod(a, b)
impl Pow for M<T>:
    fn pow(a, e: Int) -> M<T>:
        var acc = M<T>(1)
        for _ in 0..e: acc *= a
        acc
fn sq<T>(a: M<T>) -> M<T> = a * a
fn twice(a: M<Int>, b: M<Int>) -> M<Int> = a * b
print(twice(M<Int>(2), M<Int>(3)).n, sq(M<Int>(3)).n, (M<Int>(2) ** 4).n)
