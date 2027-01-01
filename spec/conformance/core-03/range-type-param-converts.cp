// expect: ok, output "1 0 3"
// rule: 03.1.4
// Conversion checks the bounds and returns the integer even when the lower bound is nonzero.
fn convert<V>(x: Int) -> V = V(x)
print(convert<0..=10>(1), convert<0..=10>(0), convert<1..=10>(3))
