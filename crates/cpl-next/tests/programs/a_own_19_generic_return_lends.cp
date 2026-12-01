// expect: ok, output "2\n1"
// rule: R05.5.3
// A generic fn returning its read argument declares `lends`, so `b` is still readable.
struct B: xs: List<Int>
fn id<T>(x: T) -> lends T = x
let b = B([1, 2])
let c = id(b)
print(c.xs[1])
print(b.xs[0])
