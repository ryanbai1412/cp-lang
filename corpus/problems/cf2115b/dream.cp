// Codeforces 2115 B: Gellyfish and Camellia Japonica.
// Each operation `c[z] = min(c[x], c[y])` creates a version node `v` with
// edges `cur[x] -> v` and `cur[y] -> v` in a version DAG (`val(v) = min` of
// its two predecessors). Processing final values `(b[i], cur[i])` in
// decreasing order of `b[i]`:
//   - every unfixed predecessor `p` of `u` must have `val(p) >= val(u)`, so
//     fixing `p = val(u)` assigns its tightest lower bound;
//   - when both predecessors of a node `w` are fixed (`indeg[w] == 0`), the
//     last one fixed equals `val(u)` (the minimum so far), forcing `val(w) = val(u)`.
// Any initial slot left unconstrained after all constraints is set to `0`.

use std.graph.directed_of_pairs

@!multitest
let (n, q): (1..=300_000, 0..=300_000) = read()
domain Slot = 1..=n
domain Step = 0..q
domain V = Slot + Step
struct Op(x: Slot, y: Slot, z: Slot)

let b: [Slot]Int = read()
let ops: [Step]Op = read()

var cur: [Slot]V = [Slot] i => V.nth(i.ord)
var edges: List<(V, V)> = []
for t in Step:
    let op = ops[t]
    let v = V.nth(n + t.ord)
    edges.push((cur[op.x], v))
    edges.push((cur[op.y], v))
    cur[op.z] = v

let g = directed_of_pairs(edges)
let rev = g.transpose()
var indeg: [V]Int = [V] u => rev[u].len
var val_of: [V]?Int = None

let targets = [(val: b[i], node: cur[i]) for i in Slot].sorted(by: e => desc(e.val))
var work: List<V> = []
fn fix(u: V, v: Int):
    if val_of[u] == None:
        val_of[u] = v
        work.push(u)

for (val, st) in targets:
    if let prev = val_of[st], prev != val:
        print(-1)
        return
    if val_of[st] == None:
        fix(st, val)
        while let u = work.pop():
            for p in rev[u]: fix(p, val)
            for w in g[u]:
                indeg[w] -= 1
                if indeg[w] == 0: fix(w, val)

print([val_of[V.nth(i.ord)] ?? 0 for i in Slot])
