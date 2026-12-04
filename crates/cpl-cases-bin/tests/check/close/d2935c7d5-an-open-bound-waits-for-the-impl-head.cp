// d2935c7d5: an impl generic in the vertex type leaves the arc's `to` open while its bound
// waits for an impl head; the call fixes `U` later. The open bound stays open until it is
// solved, never read as the error before then.
use std.graph.{Next}
domain V = 0..3
struct Chain:
    w: Int
impl<U: Domain> Next<U> for Chain:
    type Arc = (to: U, w: Int)
    fn out(self, u: U) -> yields (to: U, w: Int):
        if Int(u) + 1 < U.count: yield (to: U(Int(u) + 1), w: self.w)
let c = Chain(4)
let d = dijkstra(c, from: [(V(0), 0)])
//      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ std.graph.Paths<V, Int, std.core<V, Int>>
let r = d[V(2)]!
//      ^^^^^^^^ Int
print(r)
