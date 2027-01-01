// expect: ok, output "63 65"
// input: "65\n"
// Every level scores all remaining vertices but recurses on only one.
use std.graph.{max_clique}
let n: 2.. = read()
domain V = 0..n
var adj: [V]Bitset<V> = [V] _ => Bitset<V>.full()
for v in V: adj[v].remove(v)
print(adj[V(0)].count_intersection(adj[V(1)]), max_clique(adj).len)
