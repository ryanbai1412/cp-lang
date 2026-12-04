// expect: ok, output "2000000000 0"
// rule: 03.1.7
// `dijkstra`'s default `step: +` holds distances in `Folds<W>.Acc`, an `Int` over range weights,
// so a source list written with a literal start fits and two heaviest roads add past the range
// (corpus etsr23r3p3).
domain V = 0..3
let roads: List<(u: V, v: V, w: 1..=1e9)> = [(u: V(0), v: V(1), w: 1e9), (u: V(1), v: V(2), w: 1e9)]
let p = dijkstra(Graph.undirected(roads), from: [(V.first!, 0)])
print(p[V(2)]!, p[V(0)]!)
