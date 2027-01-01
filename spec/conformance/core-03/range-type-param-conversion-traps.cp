// expect: R0201 (checked)
// rule: 03.1.4
// V(x) is a range store when V is an integer range.
fn convert<V>(x: Int) -> V = V(x) // <- here
print(convert<1..=10>(0))
