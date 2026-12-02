// expect: ok, output "YES NO"
// rule: std.graph.contains
// An arc test on the `Graph` that `Graph.undirected` builds for edges over a plain range scans `u`'s arcs.
domain V = 1..=3
let edges: [0..2](u: V, v: V) = [(u: V(1), v: V(2)), (u: V(2), v: V(3))]
let g = Graph.undirected(edges)
print(yes(g.contains(V(3), V(2))), yes(g.contains(V(1), V(3))))
