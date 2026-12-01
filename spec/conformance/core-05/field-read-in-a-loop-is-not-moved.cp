// expect: ok, output "2\n2\n3"
// A field is a place, so binding it lends it (R05.3.6); each iteration's `.clone()` is its own, leaving `s.xs` for the next one.
struct S:
    xs: List<Int>
    n: Int
var s = S([1, 2], 3)
for i in 0..2:
    var t = s.xs.clone()
    t.push(i)
    print(s.xs.len)
s.xs.push(9)
print(s.xs.len)
