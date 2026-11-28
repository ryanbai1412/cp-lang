// expect: ok, output "5 6"
// rule: 08.2.6
// A bound through a trait alias is its traits and its `where`s: `G: WN` names `G.Arc` as
// `G: Nx` would, and `where Self.Arc: Wt` gives `G.Arc` the method `wt`, as std.graph's
// `WeightedNext` does for `dijkstra`.
trait Wt:
    fn wt(self) -> Int
trait Nx:
    type Arc
    fn arc(self) -> Self.Arc
trait WN = Nx where Self.Arc: Wt
struct E(v: Int)
impl Wt for E:
    fn wt(self) -> Int = self.v
struct G0(k: Int)
impl Nx for G0:
    type Arc = E
    fn arc(self) -> E = E(self.k)
fn pick<G: WN>(g: G) -> G.Arc = g.arc()
fn weigh<G: WN>(g: G) -> Int = pick(g).wt()
fn heavier<G: WN>(g: G) -> Int = g.arc().wt() + 1
print(weigh(G0(5)), heavier(G0(5)))
