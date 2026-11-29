// expect: ok, output "0 5 5 YES 6"
// rule: 01.6.4
// `p min= e` reads `e` whole before it writes `p`, as `p op= e` does, so `e` may read the
// array `p` is a cell of.
domain V = 0..3
var low: [V]Int = 0
low[V(1)] = 5
low[V(0)] min= low[V(1)]
low[V(2)] = 7
low[V(2)] min= low[V(1)]
var best: [V]?Int = None
let got = best[V(0)] min= low[V(2)]
if low[V(1)] max= low[V(2)] + 1: print(low[V(0)], low[V(2)], best[V(0)] ?? -1, yes(got), low[V(1)])
