// expect: E0103
// rule: 01.2.2
struct P(x: Int, y: Int)
let p = P(x: 1, y: 2)
print(max(p. // <- here
    1, 2))
