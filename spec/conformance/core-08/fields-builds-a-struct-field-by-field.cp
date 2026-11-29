// expect: ok, output "3\n6\n6 30"
// rule: 08.2.12
// engines: next
// `P(e for x in fields(p))` builds a `P` field by field, `e` checked at each field's type.
struct P(x: Int, y: Int)
let p = P(2, 5)
let q = P(x + 1 for x in fields(p))
print(q.x)
print(q.y)
let s = P(x * y for (x, y) in fields(p, q))
print("{s.x} {s.y}")
