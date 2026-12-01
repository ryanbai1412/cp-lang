// expect: ok, output "2 1 2"
// A clone of a nested field leaves the parent whole: `w.s` still reads the field afterwards (R05.3.6).
struct S:
    xs: List<Int>
    n: Int
struct W:
    s: S
let w = W(S([1], 2))
var t = w.s.xs.clone()
t.push(3)
let u = w.s
print(t.len, u.xs.len, w.s.n)
