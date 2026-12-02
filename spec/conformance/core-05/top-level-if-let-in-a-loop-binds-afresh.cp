// expect: ok, output "8 3"
// rule: R05.5.1
// A top-level `if let` inside a loop binds its name afresh each time round, as a `let` in a fn
// does, so moving it into a list leaves the next round free to bind and move it again.
fn relax(n: Int) -> ?List<Int>:
    if n == 2: return None
    [n, n]
var tot = 0
for k in 0..2:
    var all: List<List<Int>> = []
    for a in 0..4:
        if let row = relax(a): all.push(row)
        else: all.push([0])
    tot += all.len
var rows: List<List<Int>> = []
for a in 0..4:
    if let row = relax(a): rows.push(row)
print(tot, rows.len)
