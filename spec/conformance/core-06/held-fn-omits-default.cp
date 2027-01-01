// expect: ok, output "9 7"
// rule: 06.1.8
fn plus(a: Int, b: Int = 7) -> Int = a + b
fn apply(f: Int -> Int) -> Int = f(2)
let x = plus
print(apply(x), x(3, 4))
