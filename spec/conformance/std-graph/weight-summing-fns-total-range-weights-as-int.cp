// expect: ok, output "2000000000\n2000000000"
// rule: 03.1.7
// `bellman_ford` and `prim` take no operation, so each holds its sums in the weight's
// `Summand.Sum`, an `Int` over range weights.
use std.graph.{prim}
domain V = 0..3
domain E = 0..2
let es: [E](u: V, v: V, w: 1..=1e9) = [(u: V(0), v: V(1), w: 1e9), (u: V(1), v: V(2), w: 1e9)]
print(bellman_ford(Graph.directed(es), from: [(V(0), 0)])![V(2)]!)
var w: [V, V]?(1..=1e9) = None
w[V(0), V(1)] = Some(1e9)
w[V(1), V(0)] = Some(1e9)
w[V(1), V(2)] = Some(1e9)
w[V(2), V(1)] = Some(1e9)
print(prim(w)!.total)
