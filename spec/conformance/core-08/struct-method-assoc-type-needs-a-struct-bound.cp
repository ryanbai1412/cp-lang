// expect: E0204
// rule: 08.1.9
// has: "no bound on `G` declares `type Arc`"
// A struct-body method is checked once, against the struct's own bounds: with no bound on `G`,
// `G.Arc` is unknown, though an impl head bounds `G` and every instance has an `Arc`.
trait Nx<V>:
    type Arc
    fn out(self, u: V) -> yields Self.Arc
struct S<V, G>(g: G):
    fn out(self, u: V) -> yields G.Arc:  // <- here
        for a in g.out(u): yield a
impl Show for S<V, G: Nx<V>>:
    fn show(o) = "S"
