// expect: L0511
domain V = 0..2
use std.graph.{undirected_of_pairs}
let t = Rooted(undirected_of_pairs([(V(0), V(1))]), root: V(0))
for v in t.postorder: print(v) // <- here
