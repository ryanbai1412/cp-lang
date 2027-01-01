// expect: ok, output "2\n0 2\n0 1 2 3"
// A pending vertex has a distance but has not been settled.
domain V = 0..4
let g: [V]List<V> = [[1, 2], [3], [], []]
let sources = bfs(g, from: [V(0), V(2)], until: v => v == V(2))
let arcs = bfs(g, from: [V(0)], until: v => v == V(2))
let full = bfs(g, from: [V(0)])
assert sources[V(0)] == Some(0) and arcs[V(1)] == Some(1)
print([p.v for p in sources.iter()])
print([p.v for p in arcs.iter()])
print([p.v for p in full.iter()])
