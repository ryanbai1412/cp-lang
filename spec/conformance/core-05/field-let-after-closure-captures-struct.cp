// expect: ok, output "2 1 1"
// A clone of `s.xs` made after a closure reading it is captured leaves what the closure reads as it was (R05.3.6).
struct S:
    xs: List<Int>
    n: Int
let s = S([5], 1)
let f = () => s.xs.len
var t = s.xs.clone()
t.push(6)
print(t.len, f(), f())
