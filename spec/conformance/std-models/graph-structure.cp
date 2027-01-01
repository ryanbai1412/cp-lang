// expect: ok, output "ok"
// input: "1 300\n"
// model: Graph
// model: Only
// model: Complement
// model: complement
// model: only
// model: adjacency
// model: directed_of_pairs
// model: undirected_of_pairs
// model: deg
// model: next
// model: transpose
// model: arc_len
// model: peel
// model: topo
// model: smallest_topo
// model: scc
// model: condense
// model: find_cycle
// model: girth
// model: dfs
// model: reachable
// model: dag_fold
// model: count_paths
// model: reach_sets
// model: dominators
// Random digraphs and edge-labelled graphs on six vertices. Compare views,
// orders, paths, cycles and dominators with list models. Reads `seed n`.
use std.graph.{Edge, Graph, Visit, adjacency, arc_len, complement, condense, count_paths, dag_fold, dfs, directed_of_pairs, dominators, find_cycle, girth, peel, reach_sets, reachable, scc, smallest_topo, topo, undirected_of_pairs}
use std.rand.{Rng}
let seed0 = read<Int>()
let n = read<Int>()
domain V = 0..6
domain E = 0..8
fn bdfs(adj: List<List<Int>>, u: Int, via: Int, mut seen: List<Bool>, mut ev: List<(Int, Int, Int)>):
    seen[u] = true
    ev.push((0, u, via))
    for v in adj[u]:
        if seen[v]: ev.push((2, u, v))
        else: bdfs(adj, v, v, mut seen, mut ev)
    ev.push((1, u, via))
// reach[u][v]: a path of one or more arcs from u to v, with `skip` removed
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
// Distances from start with one vertex removed (6 removes none).
fn distances(adj: List<List<Int>>, start: Int, skip: Int) -> List<Int>:
    var d = List.filled(6, -1)
    if start == skip: return d
    d[start] = 0
    var queue = [start]
    var i = 0
    while i < queue.len:
        let u = queue[i]
        i += 1
        for v in adj[u]:
            if d[v] < 0 and v != skip:
                d[v] = d[u] + 1
                queue.push(v)
    d
fn kahn(adj: List<List<Int>>, least: Bool) -> List<Int>:
    var indeg = List.filled(6, 0)
    for u in 0..6:
        for v in adj[u]: indeg[v] += 1
    var q = [u for u in 0..6 if indeg[u] == 0]
    var out = List<Int>()
    var done = List.filled(6, false)
    while q.len > 0:
        var at = 0
        if least:
            for i in 0..q.len:
                if q[i] < q[at]: at = i
        let u = q[at]
        q.remove(at)
        out.push(u)
        for v in adj[u]:
            indeg[v] -= 1
            if indeg[v] == 0: q.push(v)
    out
var rng = Rng(seed0)
var bad = ""
for k in 0..n:
    let m = rng.int(0, 8)
    let dag = rng.int(0, 1) == 1
    var pairs = List<(Int, Int)>()
    for _ in 0..m:
        let (a, b) = (rng.int(0, 5), rng.int(0, 5))
        pairs.push(if dag and a > b: (b, a) elif dag and a == b: (a, (a + 1) % 6) else: (a, b))
    if dag: pairs = [p for p in pairs if p.0 < p.1]
    var adj = [List<Int>() for _ in 0..6]
    for (a, b) in pairs: adj[a].push(b)
    let vp = [(V(a), V(b)) for (a, b) in pairs]
    let g = directed_of_pairs(vp)
    let gu = undirected_of_pairs(vp)
    let ad = adjacency([(u: V(a), v: V(b)) for (a, b) in pairs])
    let gt = g.transpose()
    let gg = Graph.of([(from: V(a), arc: V(b)) for (a, b) in pairs])
    let ban = rng.int(0, 6)
    let only = g.only(keep: v => v.ord != ban)
    let missing = complement(g.clone())
    let reversed = gg.transpose()
    let lists = gg.lists()
    for u in V:
        let want = [V(v) for v in adj[u.ord]]
        var und = List<V>()
        for (a, b) in pairs:
            if a == u.ord: und.push(V(b))
            if b == u.ord: und.push(V(a))
        und.sort()
        var gus = List(gu[u])
        gus.sort()
        let tw = [V(a) for (a, b) in pairs if b == u.ord]
        var tws = tw.clone()
        tws.sort()
        if g[u] != want or ad[u] != want or g.next(u).collect() != want or g.deg(u) != want.len: bad = "op {k}: directed {u}"
        elif gus != und: bad = "op {k}: undirected {u}"
        elif gt[u] != tws: bad = "op {k}: transpose {u}"
        elif gg.next(u).collect() != want or gg.deg(u) != want.len or gg[u].len != want.len or lists[u] != want: bad = "op {k}: Graph.of {u}"
        elif reversed.next(u).collect().len != tw.len: bad = "op {k}: Graph.transpose {u}"
        elif V.any(v => gg.contains(u, v) != want.contains(v)): bad = "op {k}: contains {u}"
        let ow = if u.ord == ban: List<V>() else: [v for v in want if v.ord != ban]
        if only.out(u).collect() != ow or only.deg(u) != ow.len or g.only(from: v => v.ord != ban).deg(u) != (if u.ord == ban: 0 else: want.len): bad = "op {k}: only {u}"
        let cw = [v for v in V if v != u and not want.contains(v)]
        if missing.out(u).collect() != cw: bad = "op {k}: complement {u}"
    // edge-built graphs: arcs keep their edge and fields
    let es: [E](u: V, v: V) = [E] e => (u: V(rng.int(0, 5)), v: V(rng.int(0, 5)))
    let ws = [rng.int(0, 9) for _ in 0..8]
    let gd = Graph.directed(es)
    let gw = Graph.directed(es, keep: a => (to: a.to, w: ws[a.e.ord]))
    let gn = Graph.undirected(es)
    if gd.edges().collect() != [Edge(e, es[e].u, es[e].v) for e in E]: bad = "op {k}: edges"
    for u in V:
        let outs = [(to: es[e].v, e:) for e in E if es[e].u == u]
        if gd.out(u).collect() != outs or gd.at(u).to_list() != outs: bad = "op {k}: Graph.directed out {u}"
        if gw.out(u).map(a => arc_len(a)).collect() != [ws[e.ord] for e in E if es[e].u == u]: bad = "op {k}: keep {u}"
        if arc_len(u) != 1: bad = "op {k}: arc_len"
        let deg = E.count(e => es[e].u == u) + E.count(e => es[e].v == u)
        if gn.deg(u) != deg or gn.out(u).count() != deg: bad = "op {k}: Graph.undirected deg {u}"
    // BFS distances on the undirected edge graph, when connected.
    var neighbors = [List<Int>() for _ in 0..6]
    for e in E:
        neighbors[es[e].u.ord].push(es[e].v.ord)
        neighbors[es[e].v.ord].push(es[e].u.ord)
    let hd = [distances(neighbors, a, 6) for a in 0..6]
    if hd.all(d => d.all(x => x >= 0)):
        let h = gn.hops()
        for a in V:
            for b in V:
                if h[a, b] != hd[a.ord][b.ord]: bad = "op {k}: hops {a} {b}"
    // orders
    let r = reach_of(adj)
    let cyclic = (0..6).any(u => r[u][u])
    let fifo = kahn(adj, false)
    if peel(g) != [V(x) for x in fifo] or gg.peel() != [V(x) for x in fifo]: bad = "op {k}: peel"
    if topo(g) != (if cyclic: None else: Some([V(x) for x in fifo])): bad = "op {k}: topo"
    if smallest_topo(g) != (if cyclic: None else: Some([V(x) for x in kahn(adj, true)])): bad = "op {k}: smallest_topo"
    if let cyc = find_cycle(g):
        for i in 0..cyc.len:
            if not adj[cyc[i].ord].contains(cyc[(i + 1) % cyc.len].ord) or cyc.count(x => x == cyc[i]) != 1: bad = "op {k}: find_cycle {i}"
    elif cyclic: bad = "op {k}: find_cycle missed"
    // strong components and condensation
    let (domain C, comp) = scc(g)
    let h2 = condense(g, comp)
    for u in V:
        for v in V:
            let same = u == v or (r[u.ord][v.ord] and r[v.ord][u.ord])
            if (comp[u] == comp[v]) != same: bad = "op {k}: scc {u} {v}"
        for x in adj[u.ord]:
            if comp[u] > comp[V(x)]: bad = "op {k}: scc order {u}"
    for c in C:
        let want = [(to: comp[V(b)]) for u in V if comp[u] == c, b in adj[u.ord] if comp[V(b)] != c]
        if h2[c].len != want.len: bad = "op {k}: condense"
    let rs = reach_sets(g)
    for u in V:
        for v in V:
            if rs[u].contains(v) != (u == v or r[u.ord][v.ord]): bad = "op {k}: reach_sets {u} {v}"
    // the DFS walk and reachability
    let s = rng.int(0, 5)
    var seen = List.filled(6, false)
    var ev = List<(Int, Int, Int)>()
    bdfs(adj, s, -1, mut seen, mut ev)
    var got = List<(Int, Int, Int)>()
    for e in dfs(g, from: [V(s)]):
        match e:
            Visit.Enter(v, via) => got.push((0, v.ord, if let a = via: a.ord else: -1))
            Visit.Exit(v, via) => got.push((1, v.ord, if let a = via: a.ord else: -1))
            Visit.Again(from, via) => got.push((2, from.ord, via.ord))
    if got != ev: bad = "op {k}: dfs events"
    let pre = [V(x.1) for x in ev if x.0 == 0]
    if reachable(g, from: [V(s)]).collect() != pre: bad = "op {k}: reachable"
    var cr = reachable(missing, from: [V(s)]).collect()
    cr.sort()
    var cadj = [[v for v in 0..6 if v != u and not adj[u].contains(v)] for u in 0..6]
    let crr = reach_of(cadj)
    if cr != [v for v in V if v.ord == s or crr[s][v.ord]]: bad = "op {k}: reachable complement"
    // DAG folds: longest paths and path counts by layers of exactly L arcs
    if not cyclic:
        var lp = List.filled(6, 0)
        var cnt = List.filled(6, 0)
        var layer = List.filled(6, 0)
        layer[s] = 1
        for len in 0..7:
            var nx = List.filled(6, 0)
            for u in 0..6:
                cnt[u] += layer[u]
                for v in adj[u]:
                    nx[v] += layer[u]
            layer = nx
        for _ in 0..6:
            for (a, b) in pairs:
                lp[b] = max(lp[b], lp[a] + 1)
        if dag_fold(g, init: v => 0, step: (x, a) => x + 1, op: max) != Some([V] v => lp[v.ord]): bad = "op {k}: dag_fold"
        if count_paths<Int>(g, from: [V(s)]) != Some([V] v => cnt[v.ord]): bad = "op {k}: count_paths"
    elif dag_fold(g, init: v => 0, step: (x, a) => x + 1, op: max) != None or count_paths<Int>(g, from: [V(s)]) != None: bad = "op {k}: dag fold on a cycle"
    // dominators: d dominates v when cutting d makes v unreachable from s
    let rr = [distances(adj, s, d) for d in 0..6]
    let reach_s = [x == s or r[s][x] for x in 0..6]
    var doms = [List<Int>() for _ in 0..6]
    for v in 0..6:
        if reach_s[v]:
            for d in 0..6:
                if d == v or d == s or rr[d][v] < 0: doms[v].push(d)
    let dm = dominators(g, root: V(s))
    for v in 0..6:
        var want: ?V = None
        if reach_s[v] and v != s:
            for d in doms[v]:
                if d != v and doms[d].len == doms[v].len - 1: want = Some(V(d))
        if dm[V(v)] != want: bad = "op {k}: dominators {v}"
    var dg = 100
    for a in 0..6:
        var d = List.filled(6, 100)
        d[a] = 0
        for _ in 0..6:
            for (p, q) in pairs:
                if d[p] + 1 < d[q]: d[q] = d[p] + 1
        for (x, y) in pairs:
            if y == a and d[x] + 1 < dg: dg = d[x] + 1
    if girth(g, directed: true) != (if dg >= 100: None else: Some(dg)): bad = "op {k}: girth directed"
    if bad != "": break
print(if bad == "": "ok" else: bad)
