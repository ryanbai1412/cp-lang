// expect: ok, output "3 -4 -4"
// rule: 02.7.1
// Both tags carry the same storage shape. A copy still owns its payload.
enum Change = Gain(xs: List<Int>) | Loss(xs: List<Int>)
fn value(c: Change) -> Int = match c:
    Gain(xs) => xs[0]
    Loss(xs) => -xs[0]
var first = Change.Loss([4])
let saved = first
first = Change.Gain([3])
print(value(first), value(saved), value(saved))
