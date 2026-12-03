let (n, m): (1..=2e5, 0..=2e5) = read()
domain V = 1..=n
let es: [0..m](u: V, v: V) = read()
let g = Graph.directed(es)
var len: [V]Int = 0
for u in topo(g)!:
    for arc in g[u]:
        len[arc.to] max= len[u] + 1
print(len.max()!)
