// expect: ok, output "2"
// engines: next
domain V = 0..3
let g: [V]List<V> = [[1, 2], [2], []]
print(g.only(keep: v => v != 1).out(V(0)).collect())
