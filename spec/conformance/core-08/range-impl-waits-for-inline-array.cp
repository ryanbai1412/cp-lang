// expect: ok, output "0\n0"
// rule: 08.4.5
use std.algebra.{MaxSub, Folds}
fn reduce<D, T: Clone, M: Folds<T>>(op: M, a: ?[D]T = None) -> M.Acc where M.Acc: Clone = op.acc_monoid().id
domain D = 0..4
let a = [D] i => MaxSub.of([3, -1, 4, -9][i.ord])
let s = reduce(+, a)
print(s.try_best ?? 0)
let t = reduce(+, [D] i => MaxSub.of([3, -1, 4, -9][i.ord]))
print(t.try_best ?? 0)
