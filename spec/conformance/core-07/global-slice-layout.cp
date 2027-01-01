// expect: ok, output "4 5"
// rule: 07.4.5
let a = [3, 4, 5, 6]
let w = a[1..3]
fn value(i: Int) -> Int = w[i]
fn first() -> Int = w[1]
print(first(), value(2))
