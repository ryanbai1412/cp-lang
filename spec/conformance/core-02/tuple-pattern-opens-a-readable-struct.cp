// expect: ok, output "3 4"
// rule: R02.5.5
struct P:
    x: Int
    y: Int
let (a, b) = P(3, 4)
print(a, b)
