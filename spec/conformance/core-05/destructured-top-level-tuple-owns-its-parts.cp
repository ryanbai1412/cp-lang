// expect: ok, output "2 1"
// rule: 05.3.8
// Destructuring a top-level tuple moves its parts out of the compiler's temporary, so each
// binding owns its list and can be written through.
fn bump(mut xs: List<Int>):
    xs[0] += 1
let a = [1, 2]
var (x, y) = (a.clone(), a.clone())
bump(mut x)
print(x[0], y[0])
