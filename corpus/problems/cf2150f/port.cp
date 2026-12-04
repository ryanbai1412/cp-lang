// Source: Codeforces 2150F (Cycle Closing), https://codeforces.com/contest/2150/problem/F
// limits: 2000 ms, 250 MB
// Problem: a connected simple graph, n <= 200 (sum n^2 <= 4e4). An operation picks k, prints
//   simple paths of k vertices, then adds the edge joining each path's ends (usable only by later
//   operations). Make the graph complete, each edge exactly once, in at most 2 operations; print
//   them. Multitest.
// Solution: take a DSU spanning tree T with diameter D and let L = ceil(D / 2). Operation 1
//   (k = 3) joins j and k through each tree vertex i of which both are neighbours, if not already
//   adjacent, so all pairs at tree distance <= 2 become adjacent. Operation 2 (k = L + 1) gives
//   every other pair an L-edge path: if dist >= L, walk the tree path skipping every other vertex
//   over its first 2(dist - L) steps; else, at the median of i, j and the far diameter end, detour
//   towards that end and back to pad to L edges. O(n^3) with LCA tree paths.
// Bounds: n: 3..=200; m: n - 1..=n * (n - 1) / 2; edges.0, edges.1: 1..=n

@!multitest
let n: 3..=200 = read()
let m: n - 1..=n * (n - 1) / 2 = read()
domain V = 1..=n
let edges: [0..m](V, V) = read()
var joined_by_edge: [Pair<V>]Bool = false
var tree_edges: List<(u: V, v: V)> = []
var dsu = Dsu<V>()
for (u, v) in edges:
    joined_by_edge[u, v] = true
    if dsu.unite(u, v):
        tree_edges.push((u:, v:))
let tree = Graph.undirected(tree_edges)
let t = Rooted(tree, V.first!)
let d = t.diameter()
let half = ceil_div(d.len, 2)

// All unordered neighbor pairs (`List.pairs` yields adjacent windows only; see friction #7).
fn neighbour_pairs(i: V) -> List<(V, V)> =
    [(j.to, k.to) for (a, j) in tree[i].items, (b, k) in tree[i].items if a < b]
let skips = [[j, i, k] for i in V, (j, k) in neighbour_pairs(i) if not joined_by_edge[j, k]]
fn joined(i: V, j: V) -> Bool = joined_by_edge[i, j] or t.dist(i, j) == 2

fn route(i: V, j: V) -> List<V>:
    let p = t.path(i, j)
    let dist = p.len - 1
    if dist >= half:
        let skip = dist - half
        return [x for (z, x) in p[..2 * skip].items if z % 2 == 0] + p[2 * skip..]
    let far = [d.u, d.v].max(by: f => t.dist(i, f))!
    let meets = [t.lca(i, j), t.lca(i, far), t.lca(j, far)]
    let mid = meets[meets.argmax(by: x => t.depth(x))!]
    let stem_len = half - dist + 1
    let route = t.path(mid, far)
    let stem = route[..stem_len]
    let out = if mid == j: 1 else: 0
    let there = [x for (z, x) in stem.items if z % 2 == out]
    let back = [x for (z, x) in stem.items.rev if z % 2 != out]
    let detour = there + back
    let to_mid = t.path(i, mid)
    List(to_mid[..to_mid.len - 1]) + detour + List(t.path(mid, j)[1..])

let rest = [route(p.lo, p.hi) for p in Pair<V> if not joined(p.lo, p.hi)]
let ops = [(3, skips), (half + 1, rest)]
print(ops.len)
for (k, paths) in ops:
    print(k)
    print(paths.len)
    for path in paths: print(path)
