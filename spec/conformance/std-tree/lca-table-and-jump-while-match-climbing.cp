// expect: ok, output "YES"
fn climb<V: Clone>(par: [V]?V, v: V) -> List<V>:
    var out: List<V> = [v.clone()]
    while let p = par[out[out.len - 1]]: out.push(p.clone())
    out
var ok = true
for trial in 0..30:
    domain V = 0..25
    var adj: [V]List<V> = []
    for i in 1..25:
        let p = if trial % 2 == 0: rand(0, i - 1) else: rand(max(0, i - 3), i - 1)
        adj[V(i)].push(V(p))
        adj[V(p)].push(V(i))
    let root = V(rand(0, 24))
    let t = Rooted(adj, root: root)
    let lt = LcaTable(t)
    let par = [V] v => t.parent(v)
    // Paths run from vertex to root. Their common suffix starts at the LCA.
    let paths = [V] v => climb(par, v)
    for a in V:
        let ca = paths[a]
        let distances = [V] b => t.dist(b, a)
        for b in V:
            let cb = paths[b]
            var shared = 1
            while shared < min(ca.len, cb.len) and ca[ca.len - shared - 1] == cb[cb.len - shared - 1]:
                shared += 1
            let want = ca[ca.len - shared]
            let dist = ca.len + cb.len - 2 * shared
            if lt.lca(a, b) != want or t.lca(a, b) != want: ok = false
            if lt.dist(a, b) != dist or distances[b] != dist: ok = false
        for limit in 0..=25:
            // At index i the ancestor is i edges away and ca.len - i - 1 deep.
            let want = if limit < ca.len: Some(ca[ca.len - limit - 1]) else: None
            if t.jump_while(a, u => t.depth(u) >= limit) != want: ok = false
            let near = Some(ca[min(limit, ca.len - 1)])
            if t.jump_while(a, u => distances[u] <= limit) != near: ok = false
print(if ok: "YES" else: "NO")
