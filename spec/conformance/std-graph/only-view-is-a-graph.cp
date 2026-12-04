// expect: ok, output "0 2\n0 1 3"
// rule: std.graph.Graph.only
// `g.only(..)` is itself a graph: an algorithm that takes any `Next<V>` walks only what it keeps.
domain V = 0..4
let g: [V]List<V> = [[1, 2], [3], [3], []]
let kept = g.only(keep: v => v != 2)
let t = Rooted.forest(kept, from: [V(0)])
print(t.roots.collect())
print(reachable(kept, from: [V(0)]).collect())
