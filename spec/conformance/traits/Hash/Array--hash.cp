// expect: ok, output "YES YES 5"
// engines: next
// Cell by cell, so equal tables hash equal and a table keys a `HashMap`.
domain V = 0..2
let a: [V]Int = [1, 2]
let b: [V]Int = [1, 2]
let c: [V]Int = [2, 1]
var m = HashMap<[V]Int, Int>()
m[a] = 5
print(yes(a.hash() == b.hash()), yes(a.hash() != c.hash()), m[b])
