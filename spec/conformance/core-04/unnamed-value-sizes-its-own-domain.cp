// expect: ok, output "5 6"
// rule: 04b.1.7
// A value with no name of its own, a fn's result, keys its calls by its own domain: `mk()[1]`.
use std.seq.IndexGet
struct Wrap(xs: List<Int>):
    domain Idx = 0..xs.len
impl IndexGet<Idx, Int> for Wrap:
    fn at(self, i: Idx) -> lends Int = self.xs[i.ord]
fn mk() -> Wrap = Wrap([5, 6, 7])
let w = mk()
print(w[0], mk()[1])
