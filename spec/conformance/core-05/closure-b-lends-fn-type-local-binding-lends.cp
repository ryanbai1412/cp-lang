// expect: E0602
// rule: 05.10.18
// A fn type local to one body lends when a closure put in it does: `r` keeps `a` lent.
fn f():
    var a = [[1], [2, 3]]
    let g: Int -> List<Int> = v => a[v]
    let r = g(1)
    a.push([5]) // <- here
    print(r.len)
f()
