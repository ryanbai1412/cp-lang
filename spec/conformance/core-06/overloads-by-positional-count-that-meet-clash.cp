// expect: E0702
// rule: 06.1.6
// `p(a)` and `p(a, b = 0)` both take one positional argument, so they are one fn twice (decision 728).
fn p(a: Int, b: Int = 0) -> Int = a + b
fn p(a: Int) -> Int = a  // <- here
print(p(1))
