// expect: ok, output "42"
// rule: R04b.1.5
// A list literal given to a `[D]T` parameter fixes `D` once the walked call is typed, so the body compares its keys.
fn tri<D>(pts: [D]Int) -> List<(D, D)> = [(a, b) for a in D, b in D if pts[a] < pts[b]]
var s = 0
for (a, b) in tri([3, 1, 2]):
    assert a < b or a > b
    s += Int(a) * 10 + Int(b)
print(s)
