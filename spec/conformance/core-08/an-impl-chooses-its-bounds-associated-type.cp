// expect: ok, output "0 1 3"
// rule: 08.1.1
// `type Arc = G.Arc` meets `Next`'s `Arc: Target<V>`: `G: Next<V>` already bounds `G.Arc` so.
use std.graph.{Next}
domain V = 0..4
struct Skip<G: Next<V>>(g: G, gone: V)
impl<G: Next<V>> Next<V> for Skip<G>:
    type Arc = G.Arc

    pub fn out(self, u: V) -> yields G.Arc:
        for a in g.out(u):
            if a.to != gone: yield a
let g: [V]List<V> = [[1, 2], [3], [3], []]
print(reachable(Skip(g, V(2)), from: [V(0)]).collect())
