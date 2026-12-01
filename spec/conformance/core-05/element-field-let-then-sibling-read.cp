// expect: ok, output "3 2 2"
// A list element's field is a place: `var acc` binding it lends `ss` (R05.3.6), so the copy is `.clone()`; the list and its other elements stay whole.
struct S:
    xs: List<Int>
    n: Int
var ss = [S([1, 2], 0), S([3], 1)]
var acc = ss[0].xs.clone()
acc.push(ss[1].n)
print(acc.len, ss[0].xs.len, ss.len)
