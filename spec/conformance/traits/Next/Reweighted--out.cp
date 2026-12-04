// expect: ok, output "1 10\n2 20"
// engines: next
use std.graph.{Graph}
domain V = 0..3
domain E = 0..2
let es: [E](u: V, v: V) = [(u: 0, v: 1), (u: 0, v: 2)]
let base = Graph.directed(es)
let g = base.weighted(a => 10 * (a.e.ord + 1))
for a in g.out(V(0)): print(a.to.ord, a.w)
