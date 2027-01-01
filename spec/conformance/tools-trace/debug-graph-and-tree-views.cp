// expect: ok, output "3 7 2"
// rule: trace.4
// tool: run
// has: "Graph(n=4, arcs=6, out={0: [(to: 2, e: 0), (to: 1, e: 2)]"
// has: "Rooted(root=0, parents=[None, Some(0), Some(0), Some(1)])"
// has: "Dsu(components=3, roots=[0, 1, 0, 3])"
// has: "Fenwick(n=4, values=[0, 7, 0, 0])"
// has: "Heap(n=3, next=Some(2))"
domain V = 0..4
domain E = 0..3
let es: [E](u: V, v: V) = [(u: 0, v: 2), (u: 1, v: 3), (u: 0, v: 1)]
let g = Graph.undirected(es)
let t = Rooted(g, root: 0)
var d = Dsu<V>()
d.unite(0, 2)
var h = Heap.of([4, 2, 9])
var f = Fenwick<V, Int>()
f.add(1, 7)
debug(g)
debug(t)
debug(d, f, h)
print(d.components, f.get(1), h.pop()!)
