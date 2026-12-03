// expect: E0201
// rule: diagnostics
// lacks: "expected `U`"
// A range whose first end is already diagnosed is that error again: it holds no `Int` a later
// use of its elements could be wrong against.
fn cube(m: Int, r: Int) -> Int:
    domain U = 1..=m
    let u = oops // <- here
    let rows = (u.prev(r) ?? U.first!)..=(u.next(r) ?? U.last!)
    var n = 0
    for x in rows:
        let y: U = x
        n += y.ord
    n
print(cube(3, 1))
