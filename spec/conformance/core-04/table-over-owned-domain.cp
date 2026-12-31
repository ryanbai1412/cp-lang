// expect: ok, output "3 6"
// rule: 02.9.3 04b.1.5
domain V = 0..3
let adj: [V]List<V> = [[V(1)], [V(0), V(2)], [V(1)]]
let tree = Rooted(adj, root: V(0))
let a: [tree.Pre]Int = [tree.Pre] p => p.ord + 1
print(a[tree.pos(V(2))], a.sum())
