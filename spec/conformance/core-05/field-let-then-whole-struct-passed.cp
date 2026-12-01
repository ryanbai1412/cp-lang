// expect: ok, output "4 7 3"
// A clone of a field is the binding's own: passing the whole struct afterwards still sees the field unchanged (R05.3.6).
struct S:
    xs: List<Int>
    n: Int
fn total(s: S) -> Int = s.xs.len + s.n
let s = S([1, 2, 3], 4)
var t = s.xs.clone()
t.push(0)
print(t.len, total(s), s.xs.len)
