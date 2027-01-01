// expect: E0322
// rule: 03.2.9
// input: "1\n"
// Assigning the wrapper back into m makes its operation contain itself.
struct Monoid:
    id: Int
    op: (Int, Int) -> Int
fn dual(m: Monoid) -> Monoid = Monoid(m.id, (a, b) => m.op(b, a)) // <- here
let n: Int = read()
var m = Monoid(0, (a, b) => a * 10 + b)
if n % 2 == 1: m = dual(m)
print(m.op(1, 2))
