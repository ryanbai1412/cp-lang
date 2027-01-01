// expect: ok, output "ok"
// input: "1 300\n"
// model: chromatic_number
// model: components
// model: max_clique
// model: odd_cycle
// model: triangles
// model: two_color
// model: girth
// Simple undirected graphs on six vertices. Compare with reachability,
// edge removal, exhaustive subsets and a partition DP. Reads `seed n`.
use std.graph.{chromatic_number, components, girth, max_clique, odd_cycle, triangles, two_color}
use std.rand.{Rng}
let seed0 = read<Int>()
let n = read<Int>()
domain V = 0..6
fn reach_of(adj: List<List<Int>>) -> List<List<Bool>>:
    var r = [[false for _ in 0..6] for _ in 0..6]
    for u in 0..6:
        for v in adj[u]:
            r[u][v] = true
    for w in 0..6:
        for u in 0..6:
            if r[u][w]:
                for v in 0..6:
                    if r[w][v]: r[u][v] = true
    r
var rng = Rng(seed0)
var bad = ""
for k in 0..n:
    // a simple undirected graph: colouring, odd cycles, girth, triangles, cliques, colours
    var und = [List<Int>() for _ in 0..6]
    var am = [[false for _ in 0..6] for _ in 0..6]
    for a in 0..6:
        for b in a + 1..6:
            if rng.int(0, 2) == 0:
                am[a][b] = true
                am[b][a] = true
    for a in 0..6:
        for b in 0..6:
            if am[a][b]: und[a].push(b)
    let ug = [V] v => [V(x) for x in und[v.ord]]
    // components numbered by least vertex
    let (domain K, kc) = components(ug)
    var first = List.filled(6, -1)
    var ranks = 0
    let ur = reach_of(und)
    for x in 0..6:
        var lo = x
        for y in 0..6:
            if ur[x][y] and y < lo: lo = y
        if lo == x:
            first[x] = ranks
            ranks += 1
        if Int(kc[V(x)]) != first[lo]: bad = "op {k}: components {x}"
    if K.count != ranks: bad = "op {k}: components count"
    // girth: shortest cycle through an edge, by removing it
    var gir = 100
    for a in 0..6:
        for b in und[a]:
            if b < a: continue
            var d = List.filled(6, 100)
            d[a] = 0
            for _ in 0..6:
                for x in 0..6:
                    for y in und[x]:
                        if not ((x == a and y == b) or (x == b and y == a)) and d[x] + 1 < d[y]: d[y] = d[x] + 1
            if d[b] + 1 < gir: gir = d[b] + 1
    if girth(ug, directed: false) != (if gir >= 100: None else: Some(gir)): bad = "op {k}: girth undirected"
    var tri = 0
    for a in 0..6:
        for b in a + 1..6:
            for c in b + 1..6:
                if am[a][b] and am[b][c] and am[a][c]: tri += 1
    let ts = triangles(ug).collect()
    if ts.len != tri or ts.any(t => not (am[t.0.ord][t.1.ord] and am[t.1.ord][t.2.ord] and am[t.0.ord][t.2.ord])): bad = "op {k}: triangles"
    let bs = [V] v => Bitset.of([V(y) for y in und[v.ord]])
    var best = 0
    var indep = List.filled(64, false)
    for mask in 0..64:
        let mem = [x for x in 0..6 if (mask >> x) & 1 == 1]
        if mem.all(x => mem.all(y => x == y or am[x][y])) and mem.len > best: best = mem.len
        indep[mask] = mem.all(x => mem.all(y => not am[x][y]))
    // A bipartition is a pair of complementary independent sets.
    let odd = not (0..32).any(mask => indep[mask] and indep[63 ^ mask])
    if let col = two_color(ug):
        if odd or (0..6).any(x => und[x].any(y => col[V(x)] == col[V(y)])): bad = "op {k}: two_color"
    elif not odd: bad = "op {k}: two_color missed"
    if let oc = odd_cycle(ug):
        if oc.len % 2 == 0 or (0..oc.len).any(i => not am[oc[i].ord][oc[(i + 1) % oc.len].ord]): bad = "op {k}: odd_cycle"
    elif odd: bad = "op {k}: odd_cycle missed"
    let cl = max_clique(bs)
    if cl.len != best or cl.any(x => cl.any(y => x != y and not am[x.ord][y.ord])) or cl != cl.sorted(): bad = "op {k}: max_clique"
    var f = List.filled(64, 100)
    f[0] = 0
    for mask in 1..64:
        var sub = mask
        while sub > 0:
            if indep[sub] and f[mask ^ sub] + 1 < f[mask]: f[mask] = f[mask ^ sub] + 1
            sub = (sub - 1) & mask
    if chromatic_number(bs) != f[63]: bad = "op {k}: chromatic_number"
    if bad != "": break
print(if bad == "": "ok" else: bad)
