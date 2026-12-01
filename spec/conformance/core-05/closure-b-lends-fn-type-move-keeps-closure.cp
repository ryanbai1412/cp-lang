// expect: E0602
// rule: 05.10.18
// gap: `move` and `-> lends` in fn types aren't parsed yet
// A `move` closure owns its captures, so its lent result borrows the closure itself.
fn mk() -> (Int -> lends List<Int>):
    let adj = [[1, 2], [3]]
    move (v: Int) => adj[v]
let f = mk()
let r = f(0)
let g = f // <- here
print(r.len, g(1).len)
