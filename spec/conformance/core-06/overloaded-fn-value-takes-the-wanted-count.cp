// expect: ok, output "9 10\n20\n36"
// rule: 06.1.6
// A bare overloaded name is the form whose count the wanted fn type's parameters fit (decision 728).
fn area(r: Int) -> Int = r * r
fn area(w: Int, h: Int) -> Int = w * h
print(area(3), area(2, 5))
let f: (Int, Int) -> Int = area
print(f(4, 5))
let g: Int -> Int = area
print(g(6))
