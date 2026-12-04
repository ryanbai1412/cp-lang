// expect: ok, output "0 2"
// rule: 04.4.23
// `from:` takes a list of (vertex, distance) pairs over a graph value, as it does over a lambda.
domain V = 0..2
let roads: List<(u: V, v: V, w: 1..=9)> = [(u: V(0), v: V(1), w: 2)]
let p = dijkstra(Graph.undirected(roads), from: [(V(0), 0)])
print(p.dist[V(0)] ?? -1, p.dist[V(1)] ?? -1)
