// expect: ok, output "3 3 3\n6 6 3 3"
// input: "3\n"
// Only the first edge owns a large payload. Using it to fill the entire
// buffer calls project an extra time and copies a quadratic number of cells.
let n: 1..=10000 = read()
domain V = 0..2
domain E = 0..n
let edges: [E](u: V, v: V) = (u: 0, v: 1)
var calls = 0
fn project(a: (to: V, e: E)) -> (to: V, payload: List<Int>):
    calls += 1
    (to: a.to, payload: List.filled(if a.e.ord == 0: n else: 0, 42))
let g = Graph.directed(edges, keep: project)
print(g.arcs.len, calls, g.arcs[0].payload.len)
calls = 0
let h = Graph.undirected(edges, keep: project)
print(h.arcs.len, calls, h.arcs[0].payload.len, h.arcs[n].payload.len)
