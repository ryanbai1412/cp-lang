// expect: ok, output "1 3 6"
// rule: R07.1.6
// Two `IndexGet` impls at different keys: `t[k]` takes the one whose key `k` fits, a cut or a position.
use std.seq.{IndexGet}
struct T2<D: Ordered>(p: [D.cuts]Int):
    fn cut_at(self, c: Cut<D>) -> Int = self.p[c]
impl<D: Ordered> IndexGet<Cut<D>, Int> for T2<D>:
    fn at(self, k: Cut<D>) -> Int = self.cut_at(k)
impl<D: Ordered> IndexGet<D, Int> for T2<D>:
    fn at(self, k: D) -> Int = self.cut_at(k.r)
domain V = 0..3
var p: [V.cuts]Int = 0
for v in V: p[v.r] = p[v.l] + Int(v) + 1
let t = T2<V>(p)
print(t[V(1).l], t[V(1)], t[V(2).r])
