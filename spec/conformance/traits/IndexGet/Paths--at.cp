// expect: ok, output "5 -1"
// engines: next
// `p[v]` is `v`'s distance, `None` when the search never reached it.
domain V = 0..3
domain E = 0..1
let es: [E](u: V, v: V) = [(u: 0, v: 1)]
let p = dijkstra(Graph.directed(es).weighted(a => 5), from: [(V(0), 0)])
print(p[V(1)] ?? -1, p[V(2)] ?? -1)
