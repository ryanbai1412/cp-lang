// expect: E0602
// rule: 05.10.18
// A fn type nobody writes lends when a closure put in it does: `r` keeps `a` lent (decision 782).
fn f():
    var a = [[1], [2, 3]]
    let g = (v: Int) => a[v]
    let r = g(1)
    a.push([5]) // <- here
    print(r.len)
f()
