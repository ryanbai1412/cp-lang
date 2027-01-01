// expect: ok, output "1 3"
// rule: std.graph.Graph.matrix
// Ordered weights need no addition to choose the least parallel edge.
domain V = 0..2
domain E = 0..2
let es: [E](u: V, v: V, w: (Int, Int)) = [(u: 0, v: 1, w: (2, 0)), (u: 0, v: 1, w: (1, 3))]
let d = Graph.directed(es).matrix()
print(d[0, 1]!)
