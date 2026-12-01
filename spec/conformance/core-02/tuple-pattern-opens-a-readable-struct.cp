// expect: ok, output "3 4"
// rule: R02.5.5
// gap: tuple patterns over structs (decision 751) are not implemented yet
struct P:
    x: Int
    y: Int
let (a, b) = P(3, 4)
print(a, b)
