// expect: E0301
// rule: 04.2.18
domain V = 0..2
let g: [V]List<V> = [[1], []]
let p = bfs(g, from: [V(0)])
let i: Int = 1
print(p[i]!) // <- here
