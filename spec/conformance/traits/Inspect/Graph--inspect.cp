// expect: ok, output "Graph(n=2, arcs=1, out={0: [(to: 1, e: 0)], 1: []})"
// engines: next
use std.show.{Fmt, Inspect}
domain V = 0..2
domain E = 0..1
let edges: [E](u: V, v: V) = [(u: 0, v: 1)]
let x = Graph.directed(edges)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
