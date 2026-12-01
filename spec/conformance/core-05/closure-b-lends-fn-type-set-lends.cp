// expect: E0602
// input: "1\n"
// rule: 05.10.18
// gap: one fn type for several closures isn't built yet (decision 769)
// A set of closures lends if any member does: `r` keeps `a` lent.
var a = [[1], [2, 3]]
let k: Int = read()
let f = if k == 1: ((v: Int) => a[v]) else: ((v: Int) => [v])
let r = f(1)
a.push([5]) // <- here
print(r.len)
