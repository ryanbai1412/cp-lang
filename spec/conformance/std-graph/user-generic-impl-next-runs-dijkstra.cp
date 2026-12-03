// expect: ok, output "8"
// rule: std.graph.Next
// An impl generic in the vertex type: the arc's open `to` waits for the call to fix `U`.
use std.graph.{Next}
domain V = 0..3
struct Chain:
    w: Int
impl<U: Domain> Next<U> for Chain:
    type Arc = (to: U, w: Int)
    fn out(self, u: U) -> yields (to: U, w: Int):
        if Int(u) + 1 < U.count: yield (to: U(Int(u) + 1), w: self.w)
let c = Chain(4)
print(dijkstra(c, from: [(V(0), 0)])[V(2)]!)
