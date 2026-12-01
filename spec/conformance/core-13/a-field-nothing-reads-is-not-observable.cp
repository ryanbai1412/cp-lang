// expect: ok, output "5 2"
// rule: 13.2.14
// A field nothing reads may be dropped from the layout; the program's output is the same.
struct P(x: Int, unused: Int)
let ps = [P(5, 1), P(2, 7)]
print(ps[0].x, ps[1].x)
