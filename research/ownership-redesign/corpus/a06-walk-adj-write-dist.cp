// expect: ok
// idiom: A6
let g = [[1, 2], [2], List<Int>()]
var dist = [0, -1, -1]
for v in g[0]: dist[v] = dist[0] + 1
print(dist)
