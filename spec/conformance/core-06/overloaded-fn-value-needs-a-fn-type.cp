// expect: E0701
// rule: 06.1.6
// With no fn type wanted, a bare overloaded name says no form; the error names both (decision 728).
fn area(r: Int) -> Int = r * r
fn area(w: Int, h: Int) -> Int = w * h
let g = area  // <- here
print(g(2))
