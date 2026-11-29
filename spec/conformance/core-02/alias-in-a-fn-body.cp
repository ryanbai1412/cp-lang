// expect: ok, output "2 0"
// rule: 02.6.2
// A type alias in a fn body names its type for the rest of that body.
fn f() -> (Int, Int):
    type L = List<Int>
    type Z = Mod<7>
    let xs: L = [3, 4]
    let z: Z = Z(xs[0]) * Z(xs[1]) + Z(2)
    (xs.len, Int(z.v))
let (a, b) = f()
print(a, b)
