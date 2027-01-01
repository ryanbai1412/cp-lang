use std.algebra.FromOp
let (n, k) = read<(1..=500, 1..=1_000_000_000)>()
domain V = [n]
let lo = read<[Pair<V>]0..=1_000_000_000>()
let hi = read<[Pair<V>]0..=1_000_000_000>()
let narrow = ([Pair<V>] p => Some(k - lo[p])).symmetric(diag: None)
let wide = ([Pair<V>] p => Some(hi[p])).symmetric(diag: None)
let widest = Semiring(max, min)
let narrowest = Semiring(min, max)
fn fits(u: V, v: V) -> Bool = (wide[u, v] ?? -1) >= (narrow[u, v] ?? inf)
fn only_fits(d: [V, V]?Int) -> [V, V]?Int = [V, V] (u, v) => if u != v and fits(u, v): d[u, v] else: None
fn closes_to<A: FromOp<Int>, M: FromOp<Int>>(d: [V, V]?Int, over: Semiring<A, M>, want: [V, V]?Int) -> Bool:
    let c = d.closure(over: over)!
    (V, V).all((u, v) => u == v or c[u, v] == want[u, v])
if not (closes_to(wide, widest, wide) and closes_to(narrow, narrowest, narrow)
        and closes_to(only_fits(wide), widest, wide) and closes_to(only_fits(narrow), narrowest, narrow)):
    print("NO")
else:
    let edges = [(u: u, v: v, w: w!) for (u, v) in V.pairs() if fits(u, v), w in [wide[u, v], narrow[u, v]]]
    let low = kruskal(edges).take
    let high = kruskal(edges, by: e => desc(e.w)).take
    let keep = edges.keys.filter(e => low[e] or high[e]).collect()
    print(keep.len)
    for e in keep:
        print(edges[e].u, edges[e].v, edges[e].w)
