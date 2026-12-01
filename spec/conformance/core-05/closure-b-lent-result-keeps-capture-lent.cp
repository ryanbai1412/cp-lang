// expect: E0602
// rule: 05.10.2
// gap: today the call result is a silent copy (decision 744 covers only sort keys)
// `nb(0)` lends `adj[0]`, so `adj` stays lent while `r` lives: no silent snapshot.
var adj = [[1, 2], [3]]
let nb = (v: Int) => adj[v]
let r = nb(0)
adj[0].push(9) // <- here
print(r.len)
