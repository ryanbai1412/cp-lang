// expect: ok, output "49"
// input: "8\n"
// rule: 06.4.1
// Reweight a path at each vertex, capturing that vertex. Each endpoint
// contributes its ordinal once and each interior vertex contributes twice.
let n: 2..=200000 = read()
domain V = 0..n
domain E = 1..n
let edges = [E] e => (u: V(e.ord), v: V(e.ord + 1))
let graph = Graph.undirected(edges)
var total = 0
for v in V:
    for a in graph.weighted(a => v.ord).out(v):
        total += a.w
print(total)
