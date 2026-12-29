// expect: ok, output "3 hey z\n0 0"
// rule: 08.2.13
// engines: next
// input: "3 hey z\n"
// `T(e for _ in fields(T))` under a field-wise bound is checked once and builds each field.
trait Zero:
    fn zero() -> Self
impl Zero for Int:
    fn zero() -> Int = 0
struct P(a: Int, b: Str, c: Char)
struct Two(x: Int, y: Int)
fn read_all<T>() -> T where fields(T): Read = T(read() for _ in fields(T))
fn zeros<T>() -> T where fields(T): Zero = T(zero() for _ in fields(T))
let p: P = read_all()
print(p.a, p.b, p.c)
let z: Two = zeros()
print(z.x, z.y)
