// expect: ok, output "2 0 6"
// rule: 02.4.10
// `mut m.vals[i]!` lends the payload place to a `mut` parameter (R02.4.10).
fn bump(mut x: Int):
    x += 1
struct M(vals: List<?Int>)
var m = M([Some(1), None, Some(3)])
bump(mut m.vals[0]!)
m.vals[2]! *= 2
print(m.vals[0]!, m.vals[1] ?? 0, m.vals[2]!)
